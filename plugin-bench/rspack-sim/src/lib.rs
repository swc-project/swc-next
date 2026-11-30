use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::Instant,
};

use napi::{
    Env, Error, Result, Task,
    bindgen_prelude::{AsyncTask, Buffer, FnArgs, Function, Uint8Array},
    threadsafe_function::{ThreadsafeFunction, ThreadsafeFunctionCallMode},
};
use napi_derive::napi;
use swc_next::js::{
    CommentsOption, JsTransformApiOptions,
    parser::{JsLang, JsParserConfig},
    transformer::{
        JsTransformerConfig,
        native_plugins::{NativePlugin, PluginStage as NativeStage, transform_js_with_native_plugins},
        plugins::transform_with_callback,
        transform_js_v1,
        wasm_plugins::{PluginStage as WasmStage, WasmPlugin, transform_js_with_wasm_plugins},
    },
};

#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

type JsPluginTsfn = ThreadsafeFunction<
    FnArgs<(u32, u32, Buffer)>,
    Uint8Array,
    FnArgs<(u32, u32, Buffer)>,
    napi::Status,
    false,
>;

struct FileEntry {
    source: Vec<u8>,
    utf16_len: u32,
    filename: String,
    lang: u8, // 0=js, 1=jsx, 2=ts, 3=tsx
    encoded_config: Vec<u8>,
}

#[napi(object)]
pub struct ParallelResult {
    pub total_ms: f64,
    pub total_output_bytes: f64,
    pub error_count: u32,
    pub checksum: String,
}

enum Mode {
    Baseline,
    Native(Vec<NativePlugin<PathBuf>>),
    Wasm(Vec<WasmPlugin<PathBuf>>),
    Js { stages: u32, tsfn: Arc<JsPluginTsfn> },
}

pub struct ParallelTask {
    files: Arc<Vec<FileEntry>>,
    threads: usize,
    mode: Mode,
}

fn make_options(file: &FileEntry) -> JsTransformApiOptions {
    let lang = match file.lang {
        0 => JsLang::Js,
        1 => JsLang::Jsx,
        2 => JsLang::Ts,
        _ => JsLang::Tsx,
    };
    let is_ts = file.lang == 2 || file.lang == 3;
    JsTransformApiOptions {
        filename: Some(file.filename.clone()),
        comments: Some(CommentsOption::None),
        parser: Some(JsParserConfig {
            lang: Some(lang),
            preserve_parens: Some(true),
            ..Default::default()
        }),
        transformer: Some(JsTransformerConfig {
            jsx: Some(swc_next::BoolOr::Bool(false)),
            typescript: Some(swc_next::BoolOr::Bool(is_ts)),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= b as u64;
        *hash = hash.wrapping_mul(0x100000001b3);
    }
}

impl Task for ParallelTask {
    type Output = ParallelResult;
    type JsValue = ParallelResult;

    fn compute(&mut self) -> Result<Self::Output> {
        let n = self.files.len();
        let threads = self.threads.max(1).min(n.max(1));
        let next = AtomicUsize::new(0);
        let err_count = AtomicUsize::new(0);
        let total_bytes = AtomicUsize::new(0);
        let mut per_file_hashes = vec![0_u64; n];

        let start = Instant::now();
        let first_err: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(threads);
            for _ in 0..threads {
                let files = Arc::clone(&self.files);
                let next = &next;
                let err_count = &err_count;
                let total_bytes = &total_bytes;
                let mode = &self.mode;
                let first_err = &first_err;

                handles.push(scope.spawn(move || {
                    let mut local_hashes: Vec<(usize, u64)> = Vec::new();
                    loop {
                        let idx = next.fetch_add(1, Ordering::Relaxed);
                        if idx >= n {
                            break;
                        }
                        let file = &files[idx];
                        let source_str = unsafe { std::str::from_utf8_unchecked(&file.source) };
                        let out_res = match mode {
                            Mode::Baseline => {
                                let opts = make_options(file);
                                Ok(transform_js_v1::<true>(source_str, opts))
                            }
                            Mode::Native(plugins) => {
                                let opts = make_options(file);
                                unsafe {
                                    transform_js_with_native_plugins(source_str, opts, plugins)
                                }
                            }
                            Mode::Wasm(plugins) => {
                                let opts = make_options(file);
                                transform_js_with_wasm_plugins(source_str, opts, plugins)
                            }
                            Mode::Js { stages, tsfn } => unsafe {
                                transform_with_callback(
                                    &file.source,
                                    file.utf16_len,
                                    &file.encoded_config,
                                    *stages,
                                    |stage, ast_bytes| {
                                        let (tx, rx) =
                                            mpsc::sync_channel::<std::result::Result<Vec<u8>, String>>(1);
                                        let status = tsfn.call_with_return_value(
                                            FnArgs::from((
                                                idx as u32,
                                                stage,
                                                Buffer::from(ast_bytes),
                                            )),
                                            ThreadsafeFunctionCallMode::Blocking,
                                            move |ret: napi::Result<Uint8Array>, _env| {
                                                let _ = tx.send(
                                                    ret.map(|u| u.to_vec())
                                                        .map_err(|e| e.reason),
                                                );
                                                Ok(())
                                            },
                                        );
                                        if status != napi::Status::Ok {
                                            return Err(format!("TSFN call failed: {status:?}"));
                                        }
                                        rx.recv()
                                            .map_err(|_| "TSFN response dropped".to_owned())?
                                    },
                                )
                            },
                        };

                        match out_res {
                            Ok(output) => {
                                if !output.diagnostics.is_empty() {
                                    err_count.fetch_add(1, Ordering::Relaxed);
                                }
                                total_bytes.fetch_add(output.code.len(), Ordering::Relaxed);
                                let mut h = 0xcbf29ce484222325_u64;
                                fnv1a_update(&mut h, output.code.as_bytes());
                                local_hashes.push((idx, h));
                            }
                            Err(msg) => {
                                err_count.fetch_add(1, Ordering::Relaxed);
                                let mut guard = first_err.lock().unwrap();
                                if guard.is_none() {
                                    *guard = Some(format!("{}: {msg}", file.filename));
                                }
                            }
                        }
                    }
                    local_hashes
                }));
            }

            for handle in handles {
                for (idx, h) in handle.join().unwrap() {
                    per_file_hashes[idx] = h;
                }
            }
        });

        let total_ms = start.elapsed().as_secs_f64() * 1000.0;
        if let Some(err) = first_err.into_inner().unwrap() {
            return Err(Error::from_reason(err));
        }

        let mut combined = 0xcbf29ce484222325_u64;
        for h in per_file_hashes {
            fnv1a_update(&mut combined, &h.to_le_bytes());
        }

        Ok(ParallelResult {
            total_ms,
            total_output_bytes: total_bytes.load(Ordering::Relaxed) as f64,
            error_count: err_count.load(Ordering::Relaxed) as u32,
            checksum: format!("{combined:016x}"),
        })
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

#[napi]
pub fn run_rspack_parallel(
    sources: Vec<Buffer>,
    utf16_lens: Vec<u32>,
    filenames: Vec<String>,
    langs: Vec<u32>,
    encoded_configs: Vec<Buffer>,
    threads: u32,
    mode: String,
    plugin_paths: Vec<String>,
    stages: u32,
    js_callback: Option<Function<'_, FnArgs<(u32, u32, Buffer)>, Uint8Array>>,
) -> Result<AsyncTask<ParallelTask>> {
    let n = sources.len();
    let mut files = Vec::with_capacity(n);
    for i in 0..n {
        files.push(FileEntry {
            source: sources[i].to_vec(),
            utf16_len: utf16_lens[i],
            filename: filenames[i].clone(),
            lang: langs[i] as u8,
            encoded_config: encoded_configs.get(i).map(|b| b.to_vec()).unwrap_or_default(),
        });
    }

    let parsed_mode = match mode.as_str() {
        "baseline" => Mode::Baseline,
        "native" => Mode::Native(
            plugin_paths
                .into_iter()
                .map(|path| NativePlugin {
                    path: PathBuf::from(path),
                    config: String::new(),
                    stage: NativeStage::AfterParse,
                })
                .collect(),
        ),
        "wasm" => Mode::Wasm(
            plugin_paths
                .into_iter()
                .map(|path| WasmPlugin {
                    path: PathBuf::from(path),
                    config: String::new(),
                    stage: WasmStage::AfterParse,
                })
                .collect(),
        ),
        "js" => {
            let func = js_callback
                .ok_or_else(|| Error::from_reason("js_callback is required for js mode"))?;
            let tsfn: JsPluginTsfn = func
                .build_threadsafe_function()
                .callee_handled::<false>()
                .build()?;
            Mode::Js {
                stages,
                tsfn: Arc::new(tsfn),
            }
        }
        other => return Err(Error::from_reason(format!("unknown mode: {other}"))),
    };

    Ok(AsyncTask::new(ParallelTask {
        files: Arc::new(files),
        threads: threads as usize,
        mode: parsed_mode,
    }))
}
