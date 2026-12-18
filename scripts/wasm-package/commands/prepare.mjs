import { readdir } from "node:fs/promises";
import path from "node:path";

import { REPOSITORY_ROOT } from "../constants.mjs";
import { readJson } from "../common.mjs";
import { createNpmDirs } from "./create-npm-dirs.mjs";
import { collectArtifacts } from "./artifacts.mjs";

export default function register(cli) {
  cli
    .command("prepare", "Assemble local Wasm packages in npm/*/dist/wasm-package")
    .action(prepareWasmPackages);
}

async function prepareWasmPackages() {
  const npmRoot = path.join(REPOSITORY_ROOT, "npm");
  const entries = (await readdir(npmRoot, { withFileTypes: true }))
    .filter((entry) => entry.isDirectory())
    .sort((left, right) => left.name.localeCompare(right.name));

  for (const entry of entries) {
    const packageDir = path.join(npmRoot, entry.name);
    const packageJsonPath = path.join(packageDir, "package.json");
    let manifest;
    try {
      manifest = await readJson(packageJsonPath, "package.json");
    } catch {
      continue;
    }
    if (manifest.private === true || !manifest.wasm) continue;

    const targetDir = path.join(packageDir, "dist", "wasm-package");
    const distDir = path.join(packageDir, "dist");
    const options = {
      cwd: REPOSITORY_ROOT,
      packageJsonPath,
      npmDir: targetDir,
      outputDir: distDir,
      directOutput: true,
      shallow: true,
    };
    await createNpmDirs(options);
    await collectArtifacts(options);
  }
}
