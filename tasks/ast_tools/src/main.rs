use std::{
    env,
    fmt::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use cargo_metadata::Message;
use sha2::{Digest, Sha256};

use crate::{
    derive::ast_clone_in::ast_clone_in,
    generator::{
        ast_builder::ast_builder, ast_compare::ast_compare, ast_node::ast_node,
        ast_payload::ast_payload, ast_property::ast_property, ast_variants::ast_variants,
        ast_visitor::ast_visitor, estree_decoder::estree_decoder, estree_encoder::estree_encoder,
        estree_types::estree_types,
    },
    output::RawOutput,
    parse::parse_files,
};

pub(crate) mod derive;
pub(crate) mod estree;
pub(crate) mod generator;
pub(crate) mod generator_ffi2;
pub(crate) mod output;
pub(crate) mod parse;
pub(crate) mod schema;
pub(crate) mod util;

const SOURCE_PATHS: &[&str] = &[
    "crates/swc_ecma_ast/src/ast/mod.rs",
    "crates/swc_ecma_ast/src/ast/js.rs",
    "crates/swc_ecma_ast/src/ast/ts.rs",
    "crates/swc_ecma_ast/src/ast/jsx.rs",
];

const AST_CRATE_PATH: &str = "swc_ecma_ast";

fn main() -> std::io::Result<()> {
    let schema = parse_files(SOURCE_PATHS);

    estree_types(&schema).write_to_file()?;

    let ast_builder = ast_builder(&schema);
    ast_builder.write_to_file().unwrap();

    let ast_payload = ast_payload(&schema);
    ast_payload.write_to_file().unwrap();

    let ast_property_ret = ast_property(&schema);
    ast_property_ret.write_to_file()?;

    ast_node(&schema).write_to_file()?;

    ast_clone_in(&schema).write_to_file()?;

    ast_visitor(&schema).write_to_file()?;

    ast_variants(&schema).write_to_file()?;
    ast_compare(&schema).write_to_file()?;
    for output in generator::wasm_accessors::wasm_accessors(&schema) {
        output.write_to_file()?;
    }
    generator::wasm_accessors::write_guest_wire()?;

    for output in estree_decoder(&schema) {
        output.write_to_file()?;
    }

    for output in estree_encoder(&schema) {
        output.write_to_file()?;
    }

    for output in generator::estree_visitor_keys::estree_visitor_keys(&schema) {
        output.write_to_file()?;
    }
    for output in generator_ffi2::ffi2(&schema) {
        output.write_to_file()?;
    }
    for output in generator_ffi2::visitor_keys(&schema) {
        output.write_to_file()?;
    }

    build_provider()?;
    Ok(())
}

/// Builds the AST provider Wasm module that `swc_next` embeds.
fn build_provider() -> std::io::Result<()> {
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
            "build",
            "--locked",
            "-p",
            "swc_next_ecma_ast_provider",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            "wasm-release",
            "--message-format=json-render-diagnostics",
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
    let destination = "crates/swc/src/js/transformer/wasm_plugin/prebuilt/provider.wasm";
    if let Some(parent) = std::path::Path::new(destination).parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(source.as_std_path(), destination)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        std::fs::set_permissions(destination, std::fs::Permissions::from_mode(0o644))?;
    }

    let digest = Sha256::digest(std::fs::read(destination)?);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        write!(hex, "{byte:02x}").unwrap();
    }
    RawOutput {
        path: "crates/swc/src/js/transformer/wasm_plugin/prebuilt/provider.wasm.sha2sum".to_owned(),
        content: hex.into_bytes(),
    }
    .write_to_file()?;
    Ok(())
}
