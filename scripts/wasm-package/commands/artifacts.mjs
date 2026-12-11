import { copyFile, readFile, readdir, writeFile } from "node:fs/promises";
import path from "node:path";

import { fail, readContext } from "../common.mjs";

const INIT_DECLARATION = `
/**
 * Initializes the WebAssembly binding. Call this once before using the browser API.
 * Only the first call performs initialization; subsequent calls are idempotent no-ops.
 */
export default function init(): Promise<void>;
`;

export default function register(cli) {
  cli
    .command("artifacts", "Collect Wasm build artifacts")
    .option("-o, -d, --output-dir <directory>", "Build artifacts directory")
    .action(collectArtifacts);
}

export async function collectArtifacts(userOptions = {}) {
  const context = await readContext(userOptions);
  if (context.options.dryRun) fail("artifacts does not support --dry-run");

  const outputDirectory = path.resolve(
    context.options.cwd,
    context.options.outputDir,
  );
  const artifactNames = Object.values(context.names);
  const copied = [];
  for (const artifactName of artifactNames) {
    const matches = await findArtifacts(
      outputDirectory,
      artifactName,
      [],
      context.options.shallow,
    );
    if (matches.length === 0)
      fail(`missing WebAssembly artifact: ${artifactName}`);
    if (matches.length > 1) {
      fail(
        `duplicate WebAssembly artifact ${artifactName}: ${matches.join(", ")}`,
      );
    }
    const destination = path.join(context.bindingDirectory, artifactName);
    await copyFile(matches[0], destination);
    copied.push({ destination, source: matches[0] });
  }

  const bindingDtsSource = path.join(
    context.packageDirectory,
    "src-js",
    "binding.d.ts",
  );
  const bindingDtsDest = path.join(context.bindingDirectory, "binding.d.ts");
  await copyFile(bindingDtsSource, bindingDtsDest);
  copied.push({ destination: bindingDtsDest, source: bindingDtsSource });

  if (context.hasApi) {
    const apiSource = path.join(
      context.packageDirectory,
      "dist",
      "wasm",
      "api.js",
    );
    const apiDest = path.join(context.bindingDirectory, "api.js");
    await copyFile(apiSource, apiDest);
    copied.push({ destination: apiDest, source: apiSource });

    const indexDtsSource = path.join(
      context.packageDirectory,
      "src-js",
      "index.d.ts",
    );
    const indexDtsContent = await readFile(indexDtsSource, "utf8");
    const indexDtsDest = path.join(context.bindingDirectory, "index.d.ts");
    await writeFile(
      indexDtsDest,
      `${indexDtsContent.trimEnd()}\n${INIT_DECLARATION}`,
    );
    copied.push({ destination: indexDtsDest, source: indexDtsSource });

    for (const subpath of context.config.subpaths ?? []) {
      const jsSource = path.join(
        context.packageDirectory,
        "dist",
        "wasm",
        `${subpath}.js`,
      );
      const jsDest = path.join(context.bindingDirectory, `${subpath}.js`);
      await copyFile(jsSource, jsDest);
      copied.push({ destination: jsDest, source: jsSource });

      const dtsSource = path.join(
        context.packageDirectory,
        "src-js",
        `${subpath}.d.ts`,
      );
      const dtsDest = path.join(context.bindingDirectory, `${subpath}.d.ts`);
      await copyFile(dtsSource, dtsDest);
      copied.push({ destination: dtsDest, source: dtsSource });
    }
  }

  return { artifacts: copied };
}

async function findArtifacts(
  directory,
  artifactName,
  matches = [],
  shallow = false,
) {
  let entries;
  try {
    entries = await readdir(directory, { withFileTypes: true });
  } catch (error) {
    fail(`cannot read artifact directory ${directory}: ${error.message}`);
  }
  for (const entry of entries) {
    const entryPath = path.join(directory, entry.name);
    if (
      !shallow &&
      entry.isDirectory() &&
      entry.name !== "node_modules" &&
      entry.name !== "wasm-package"
    ) {
      await findArtifacts(entryPath, artifactName, matches, shallow);
    } else if (entry.isFile() && entry.name === artifactName) {
      matches.push(entryPath);
    }
  }
  return matches;
}
