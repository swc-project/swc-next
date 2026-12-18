import { execFileSync } from "node:child_process";
import { copyFile, mkdir } from "node:fs/promises";

const pkg = new URL("../", import.meta.url);
const args = process.argv.slice(2);
const hasProfile = args.some((arg) => arg === "--profile" || arg.startsWith("--profile=") || arg === "--release" || arg === "-r");
const messages = execFileSync(
  "cargo",
  [
    "+nightly", "rustc", "-Zbuild-std=std,panic_abort",
    "--config", 'target.wasm32-unknown-unknown.rustflags=["-Crelocation-model=pic"]',
    "--locked", "--lib", "--crate-type", "cdylib", "--target", "wasm32-unknown-unknown",
    ...(hasProfile ? [] : ["--profile", "wasm-release"]), ...args,
    "--message-format=json-render-diagnostics", "--",
    "-Clink-arg=--shared", "-Clink-arg=-Bsymbolic",
    "-Clink-arg=--export-if-defined=__wasm_call_ctors",
  ],
  { cwd: pkg, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] },
);
const artifact = messages.trimEnd().split("\n").map((line) => JSON.parse(line)).find(
  ({ reason, target }) => reason === "compiler-artifact" && target.name === "swc_next_ecma_react_compiler",
);
const wasm = artifact?.filenames.find((name) => name.endsWith(".wasm"));
if (!wasm) throw new Error("Cargo did not produce the React Compiler Wasm plugin");

const dist = new URL("dist/", pkg);
await mkdir(dist, { recursive: true });
await copyFile(wasm, new URL("react-compiler.wasm", dist));
for (const file of ["LICENSE", "THIRD_PARTY_NOTICES"]) {
  await copyFile(new URL(`../../../${file}`, pkg), new URL(file, dist));
}
