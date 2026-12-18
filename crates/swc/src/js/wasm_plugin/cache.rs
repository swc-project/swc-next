use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use sha2::{Digest, Sha256};
use swc_next_ecma_ast_provider::abi::ABI_VERSION;
use wasmtime::{Engine, Module};

/// On-disk cache of compiled Wasmtime modules, keyed before linking.
pub(super) struct Cache {
    dir: PathBuf,
    key_prefix: Sha256,
}

impl Cache {
    pub(super) fn new(dir: PathBuf, engine: &Engine, provider_hash: &[u8; 32]) -> Self {
        let mut compatibility = DefaultHasher::new();
        engine
            .precompile_compatibility_hash()
            .hash(&mut compatibility);
        let mut key_prefix = Sha256::new();
        key_prefix.update(compatibility.finish().to_le_bytes());
        key_prefix.update(provider_hash);
        key_prefix.update(ABI_VERSION.to_le_bytes());

        Self { dir, key_prefix }
    }

    pub(super) fn key(&self, role: super::compose::Role, plugin: &[u8]) -> [u8; 32] {
        let mut hasher = self.key_prefix.clone();
        hasher.update([match role {
            super::compose::Role::Main => 0,
            super::compose::Role::Side => 1,
        }]);
        hasher.update(plugin);
        hasher.finalize().into()
    }

    /// # Safety
    ///
    /// Cache files must have been written by SWC and left unmodified since.
    pub(super) unsafe fn load(&self, key: &[u8; 32], engine: &Engine) -> Option<Module> {
        let file = fs::read(self.path(key)).ok()?;
        let (bytes, digest) = file.split_at(file.len().checked_sub(32)?);
        if Sha256::digest(bytes).as_slice() != digest {
            return None;
        }
        // SAFETY: The cache only stores serialized modules, and the caller
        // ensures the cache files are trusted. The digest detects damage.
        unsafe { Module::deserialize(engine, bytes) }.ok()
    }

    pub(super) fn store(&self, key: &[u8; 32], module: &Module) {
        let Ok(bytes) = module.serialize() else {
            return;
        };
        if create_cache_dir(&self.dir).is_err() {
            return;
        }
        let path = self.path(key);
        let temp = path.with_extension(format!(
            "tmp-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let Ok(mut file) = fs::File::create_new(&temp) else {
            return;
        };
        let written = file
            .write_all(&bytes)
            .and_then(|()| file.write_all(&Sha256::digest(&bytes)));
        drop(file);
        if written.is_err() || fs::rename(&temp, &path).is_err() {
            let _ = fs::remove_file(&temp);
        }
    }

    fn path(&self, key: &[u8; 32]) -> PathBuf {
        self.dir.join(format!("{}.cwasm", hex(key)))
    }
}

fn create_cache_dir(path: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(path)
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}
