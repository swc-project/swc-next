use std::{
    env,
    fmt::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use cargo_metadata::Message;
use sha2::{Digest, Sha256};

use crate::output::RawOutput;

/// Builds the AST provider Wasm module that `swc_next` embeds.
pub(crate) fn build_provider() -> std::io::Result<()> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let project_dir = env::current_dir()?;
    let cargo_home = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|home| home.join(".cargo")))
        .ok_or_else(|| std::io::Error::other("could not find the Cargo home directory"))?;
    let registry = std::path::absolute(cargo_home.join("registry"))?;
    // Panic locations can embed source paths even in a stripped Wasm module.
    let remaps = [
        format!("--remap-path-prefix={}=.", project_dir.display()),
        format!("--remap-path-prefix={}=/cargo/registry", registry.display()),
    ];
    let mut command = Command::new(cargo);
    // Cargo gives the flag environment variables precedence over target settings.
    let flags = env::var("CARGO_ENCODED_RUSTFLAGS").or_else(|error| match error {
        env::VarError::NotPresent => env::var("RUSTFLAGS").map(|flags| {
            flags
                .split(' ')
                .filter(|flag| !flag.is_empty())
                .collect::<Vec<_>>()
                .join("\x1f")
        }),
        error => Err(error),
    });
    match flags {
        Ok(mut flags) => {
            if !flags.is_empty() {
                flags.push('\x1f');
            }
            flags.push_str(&remaps.join("\x1f"));
            command.env("CARGO_ENCODED_RUSTFLAGS", flags);
        }
        Err(env::VarError::NotPresent) => {
            command.args([
                "--config",
                &format!("target.wasm32-unknown-unknown.rustflags = {remaps:?}"),
            ]);
        }
        Err(error) => return Err(std::io::Error::other(error)),
    }
    let output = command
        .args([
            "rustc",
            "--lib",
            "--crate-type",
            "cdylib",
            "--locked",
            "-p",
            "swc_next_ecma_ast_provider",
            "--features",
            "wasm",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            "wasm-release",
            "--message-format=json-render-diagnostics",
            "--",
            "-Clink-arg=--export=__stack_pointer",
        ])
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(std::io::Error::other(
            "failed to build the AST provider Wasm module",
        ));
    }

    let mut source = None;
    for message in Message::parse_stream(output.stdout.as_slice()) {
        if let Message::CompilerArtifact(artifact) = message? {
            source = artifact
                .filenames
                .into_iter()
                .find(|path| path.file_name() == Some("swc_next_ecma_ast_provider.wasm"))
                .or(source);
        }
    }
    let source = source.ok_or_else(|| {
        std::io::Error::other("cargo build did not produce swc_next_ecma_ast_provider.wasm")
    })?;
    let destination = "crates/swc_next_plugin_runtime/src/prebuilt/provider.wasm";
    if let Some(parent) = std::path::Path::new(destination).parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(source.as_std_path(), destination)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;

        std::fs::set_permissions(destination, std::fs::Permissions::from_mode(0o644))?;
    }

    let digest = Sha256::digest(std::fs::read(destination)?);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        write!(hex, "{byte:02x}").unwrap();
    }
    RawOutput {
        path: "crates/swc_next_plugin_runtime/src/prebuilt/provider.wasm.sha2sum".to_owned(),
        content: hex.into_bytes(),
    }
    .write_to_file()?;
    Ok(())
}
