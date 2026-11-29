import { execFileSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const root = fileURLToPath(new URL("../", import.meta.url));
export const pluginSource = fileURLToPath(new URL("./plugins.rs", import.meta.url));
export const workloads = ["styled", "react", "env", "empty"];
export const nativeSuffix = { darwin: ".dylib", linux: ".so", win32: ".dll" }[process.platform];
export const artifacts = resolve(process.env.SWC_PLUGIN_ARTIFACTS || join(root, "target/transform-plugin-bench"));

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  for (const kind of ["plain", "instrumented"]) {
    const directory = join(artifacts, kind);
    mkdirSync(directory, { recursive: true });
    for (const workload of workloads) {
      for (const [extension, target] of [[nativeSuffix, []], [".wasm", ["--target=wasm32-unknown-unknown"]]]) {
        execFileSync(process.env.RUSTC || "rustc", [
          "--edition=2024", "--crate-type=cdylib", "-Copt-level=3", "-Clto=fat", "-Ccodegen-units=1",
          "-Cpanic=abort", "-Cstrip=symbols", ...target, ...(kind === "instrumented" ? ["--cfg=instrument"] : []),
          pluginSource, "-o", join(directory, workload + extension),
        ], { cwd: root, stdio: "inherit", env: { ...process.env, SWC_WORKLOAD: workload } });
      }
    }
  }
}
