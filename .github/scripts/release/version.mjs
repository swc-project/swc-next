#!/usr/bin/env node

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const scriptDirectory = path.dirname(fileURLToPath(import.meta.url));
const repositoryRoot = path.resolve(scriptDirectory, "../../..");

function fail(message) {
  throw new Error(`release-version: ${message}`);
}

function readManifest(relativePath) {
  return JSON.parse(
    fs.readFileSync(path.join(repositoryRoot, relativePath), "utf8")
  );
}

function npmManifestPaths() {
  const paths = ["package.json"];
  for (const parent of ["npm", "packages", "plugins/wasm"]) {
    for (const entry of fs
      .readdirSync(path.join(repositoryRoot, parent), { withFileTypes: true })
      .filter((entry) => entry.isDirectory())
      .sort((left, right) => left.name.localeCompare(right.name))) {
      const manifestPath = `${parent}/${entry.name}/package.json`;
      if (fs.existsSync(path.join(repositoryRoot, manifestPath))) {
        paths.push(manifestPath);
      }
    }
  }
  return paths;
}

function packages() {
  return npmManifestPaths()
    .slice(1)
    .map((manifestPath) => {
      const manifest = readManifest(manifestPath);
      return { directory: path.dirname(manifestPath), manifest };
    });
}

export function npmPackages() {
  return packages().filter(
    ({ manifest }) => manifest.private !== true && manifest.napi,
  );
}

export function wasmPackages() {
  return packages().filter(
    ({ manifest }) => manifest.private !== true && manifest.wasm,
  );
}

export function jsPackages() {
  return packages().filter(
    ({ manifest }) => manifest.private !== true && !manifest.napi,
  );
}

function writeCargoWorkspaceDependencies(version) {
  const releaseNames = new Set(releaseCrates().map(({ name }) => name));
  const manifestPath = path.join(repositoryRoot, "Cargo.toml");
  const manifest = fs.readFileSync(manifestPath, "utf8");
  let isWorkspaceDependencies = false;
  const updatedManifest = manifest
    .split("\n")
    .map((line) => {
      const trimmedLine = line.trimStart();
      if (trimmedLine.startsWith("[")) {
        isWorkspaceDependencies = /^\[workspace\.dependencies\]\s*(?:#.*)?$/.test(
          trimmedLine,
        );
      }
      if (!isWorkspaceDependencies) return line;

      const entry = line.match(/^\s*([\w-]+)\s*=\s*\{([^{}]*)\}/);
      if (
        !entry || !releaseNames.has(entry[1]) || !/(?:^|,)\s*path\s*=/.test(entry[2])
      ) {
        return line;
      }
      const updatedEntry = entry[0].replace(
        /([,{]\s*version\s*=\s*"\^?)\d+\.\d+\.\d+(?=")/,
        (_, prefix) => `${prefix}${version}`,
      );
      return updatedEntry + line.slice(entry[0].length);
    })
    .join("\n");
  if (updatedManifest !== manifest) {
    fs.writeFileSync(manifestPath, updatedManifest);
  }
}

function writeVersion(version) {
  if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version)) {
    fail(`unsupported version: ${version}`);
  }

  writeCargoWorkspaceDependencies(version);

  for (const manifestPath of npmManifestPaths()) {
    const manifest = readManifest(manifestPath);
    if (manifest.napi && manifest.private !== true) {
      const bindingLoaderPath = path.join(
        repositoryRoot,
        path.dirname(manifestPath),
        "src-js/binding.js"
      );
      const bindingLoader = fs.readFileSync(bindingLoaderPath, "utf8");
      const updatedBindingLoader = bindingLoader
        .replaceAll(
          `bindingPackageVersion !== '${manifest.version}'`,
          `bindingPackageVersion !== '${version}'`
        )
        .replaceAll(
          `expected ${manifest.version} but got`,
          `expected ${version} but got`
        );
      if (updatedBindingLoader === bindingLoader) {
        fail(`binding loader does not contain version ${manifest.version}`);
      }
      fs.writeFileSync(
        bindingLoaderPath,
        updatedBindingLoader
      );
    }
    manifest.version = version;
    fs.writeFileSync(
      path.join(repositoryRoot, manifestPath),
      `${JSON.stringify(manifest, null, 2)}\n`
    );
  }
}

function releaseCrates() {
  const metadata = JSON.parse(
    execFileSync("cargo", ["metadata", "--no-deps", "--format-version", "1"], {
      cwd: repositoryRoot,
      encoding: "utf8",
    })
  );
  return metadata.packages
    .filter(({ name }) => name === "swc_next" || name.startsWith("swc_next_"))
    .filter(({ publish }) => publish === null || publish.includes("crates-io"));
}

function cargoVersion() {
  const versions = new Set(releaseCrates().map(({ version }) => version));
  if (versions.size !== 1) fail("Rust workspace versions are not synchronized");
  return versions.values().next().value;
}

function main() {
  const [command, argument, ...extraArguments] = process.argv.slice(2);
  if (extraArguments.length > 0) fail("too many arguments");

  if (command === "write" && argument) {
    writeVersion(argument);
  } else if (command === "cargo-version" && !argument) {
    console.log(cargoVersion());
  } else if (command === "npm-packages" && !argument) {
    for (const { directory } of npmPackages()) console.log(directory);
  } else if (command === "wasm-packages" && !argument) {
    for (const { directory } of wasmPackages()) console.log(directory);
  } else {
    fail(
      "usage: version.mjs write <version>|cargo-version|npm-packages|wasm-packages"
    );
  }
}

if (
  process.argv[1] &&
  path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  try {
    main();
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exit(1);
  }
}
