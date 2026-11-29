import { execFileSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const root = fileURLToPath(new URL("../", import.meta.url));
export const workloads = ["styled", "react", "env", "empty"];
export const nativeSuffix = { darwin: ".dylib", linux: ".so", win32: ".dll" }[process.platform];
export const artifacts = resolve(process.env.SWC_PLUGIN_ARTIFACTS || join(root, "target/transform-plugin-bench"));

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const targets = [
    ["native.rs", nativeSuffix, []],
    ["wasm.rs", ".wasm", ["--target=wasm32-unknown-unknown"]],
  ];
  for (const kind of ["plain", "instrumented"]) {
    const directory = join(artifacts, kind);
    mkdirSync(directory, { recursive: true });
    for (const workload of workloads) {
      for (const [source, extension, target] of targets) {
        execFileSync(process.env.RUSTC || "rustc", [
          "--edition=2024", "--crate-type=cdylib", "-Copt-level=3", "-Clto=fat", "-Ccodegen-units=1",
          "-Cpanic=abort", "-Cstrip=symbols", ...target, ...(kind === "instrumented" ? ["--cfg=instrument"] : []),
          fileURLToPath(new URL(`./plugins/${workload}/${source}`, import.meta.url)),
          "-o", join(directory, workload + extension),
        ], { cwd: root, stdio: "inherit" });
      }
    }
  }
}
