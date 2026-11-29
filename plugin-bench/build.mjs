import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const root = fileURLToPath(new URL("../", import.meta.url));
export const workloads = ["styled", "react", "env", "empty"];
export const nativeSuffix = { darwin: ".dylib", linux: ".so", win32: ".dll" }[process.platform];
const nativePrefix = process.platform === "win32" ? "" : "lib";
export const artifacts = resolve(process.env.SWC_PLUGIN_ARTIFACTS || join(root, "target/transform-plugin-bench"));

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const manifest = fileURLToPath(new URL("./plugins/Cargo.toml", import.meta.url));
  const cargoTargetDir = join(artifacts, "cargo-target");
  for (const kind of ["plain", "instrumented"]) {
    const directory = join(artifacts, kind);
    mkdirSync(directory, { recursive: true });
    const featureArgs = kind === "instrumented" ? ["--features", "bench_timing"] : [];

    // Native cdylibs
    execFileSync(process.env.CARGO || "cargo", [
      "build",
      "--manifest-path", manifest,
      "--target-dir", cargoTargetDir,
      "--profile", "bench-plugin",
      "--workspace",
      ...featureArgs,
    ], { cwd: root, stdio: "inherit" });

    for (const workload of workloads) {
      copyFileSync(
        join(cargoTargetDir, "bench-plugin", `${nativePrefix}bench_plugin_${workload}${nativeSuffix}`),
        join(directory, `${workload}${nativeSuffix}`),
      );
    }

    // Wasm cdylibs
    execFileSync(process.env.CARGO || "cargo", [
      "build",
      "--manifest-path", manifest,
      "--target-dir", cargoTargetDir,
      "--profile", "bench-plugin",
      "--target", "wasm32-unknown-unknown",
      "--workspace",
      ...featureArgs,
    ], { cwd: root, stdio: "inherit" });

    for (const workload of workloads) {
      copyFileSync(
        join(cargoTargetDir, "wasm32-unknown-unknown", "bench-plugin", `bench_plugin_${workload}.wasm`),
        join(directory, `${workload}.wasm`),
      );
    }
  }
}
