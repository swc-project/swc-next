#!/usr/bin/env node

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { jsPackages, npmPackages } from "./version.mjs";

const scriptDirectory = path.dirname(fileURLToPath(import.meta.url));
const repositoryRoot = path.resolve(scriptDirectory, "../../..");

function readManifest(directory) {
  return JSON.parse(
    fs.readFileSync(path.join(directory, "package.json"), "utf8")
  );
}

function checkFiles(directory, manifest) {
  for (const file of manifest.files ?? []) {
    if (!fs.globSync(file, { cwd: directory }).length) {
      throw new Error(`${manifest.name} is missing ${file}`);
    }
  }
}

function parsePackageFilter(rawPackages) {
  if (!rawPackages) return null;
  const entries = rawPackages
    .split(/[\s,]+/)
    .map((entry) => entry.trim())
    .filter(Boolean);
  if (entries.length === 0) {
    throw new Error("--packages must specify at least one package directory");
  }
  return new Set(entries);
}

function topologicalSort(packages) {
  const byName = new Map(packages.map((pkg) => [pkg.manifest.name, pkg]));
  const visited = new Set();
  const visiting = new Set();
  const ordered = [];

  function visit(pkg) {
    const name = pkg.manifest.name;
    if (visited.has(name)) return;
    if (visiting.has(name)) {
      throw new Error(`cyclic dependency detected at ${name}`);
    }
    visiting.add(name);
    for (const dependency of Object.keys(pkg.manifest.dependencies ?? {})) {
      const target = byName.get(dependency);
      if (target) visit(target);
    }
    visiting.delete(name);
    visited.add(name);
    ordered.push(pkg);
  }

  for (const pkg of packages) {
    visit(pkg);
  }
  return ordered;
}

function collectPackages(releaseRoot, selectedDirectories = null) {
  const allNpm = npmPackages();
  const allJs = jsPackages();

  if (selectedDirectories) {
    const knownDirectories = new Set(
      [...allNpm, ...allJs].map(({ directory }) => directory),
    );
    for (const directory of selectedDirectories) {
      if (!knownDirectories.has(directory)) {
        throw new Error(`unknown publishable package directory: ${directory}`);
      }
    }
  }

  const targetNpm = selectedDirectories
    ? allNpm.filter(({ directory }) => selectedDirectories.has(directory))
    : allNpm;
  const targetJs = selectedDirectories
    ? allJs.filter(({ directory }) => selectedDirectories.has(directory))
    : allJs;

  if (targetNpm.length === 0 && targetJs.length === 0) {
    throw new Error("no packages selected to publish");
  }

  const bindings = [];
  const apiPackages = [];

  for (const { directory, manifest } of targetNpm) {
    const apiRoot = path.join(repositoryRoot, directory);
    const apiManifest = readManifest(apiRoot);
    const component = path.basename(directory);
    const bindingsRoot = path.join(releaseRoot, component);
    const expectedNativeBindings = new Map(
      Object.entries(apiManifest.optionalDependencies ?? {})
    );

    if (expectedNativeBindings.size !== manifest.napi.targets.length) {
      throw new Error(`${apiManifest.name} optionalDependencies are incomplete`);
    }
    const expectedBindings = new Map(expectedNativeBindings);
    if (manifest.wasm) {
      expectedBindings.set(manifest.wasm.packageName, apiManifest.version);
    }

    const actualBindings = new Set();
    for (const entry of fs
      .readdirSync(bindingsRoot, { withFileTypes: true })
      .filter((entry) => entry.isDirectory())
      .sort((left, right) => left.name.localeCompare(right.name))) {
      const bindingRoot = path.join(bindingsRoot, entry.name);
      const binding = readManifest(bindingRoot);
      if (!expectedBindings.has(binding.name)) {
        throw new Error(`unexpected binding package: ${binding.name}`);
      }
      if (actualBindings.has(binding.name)) {
        throw new Error(`duplicate binding package: ${binding.name}`);
      }
      if (
        binding.version !== apiManifest.version ||
        expectedBindings.get(binding.name) !== apiManifest.version
      ) {
        throw new Error(`${binding.name} does not match ${apiManifest.version}`);
      }
      actualBindings.add(binding.name);
      checkFiles(bindingRoot, binding);
      bindings.push({ directory: bindingRoot, manifest: binding });
    }

    if (actualBindings.size !== expectedBindings.size) {
      const missing = [...expectedBindings.keys()].filter(
        (name) => !actualBindings.has(name)
      );
      throw new Error(
        `missing ${apiManifest.name} bindings: ${missing.join(", ")}`
      );
    }

    checkFiles(apiRoot, apiManifest);
    apiPackages.push({ directory: apiRoot, manifest: apiManifest });
  }

  const javascript = targetJs.map(({ directory, manifest }) => {
    const packageRoot = path.join(repositoryRoot, directory);
    checkFiles(packageRoot, manifest);
    return { directory: packageRoot, manifest };
  });
  const versions = new Set(
    [...javascript, ...apiPackages].map(({ manifest }) => manifest.version),
  );
  if (versions.size !== 1) {
    throw new Error("NPM package versions are not synchronized");
  }

  const apiNames = new Set(apiPackages.map(({ manifest }) => manifest.name));
  const dependsOnApi = ({ manifest }) =>
    Object.keys(manifest.dependencies ?? {}).some((name) => apiNames.has(name));
  const baseJavascript = topologicalSort(
    javascript.filter((pkg) => !dependsOnApi(pkg)),
  );
  const dependentJavascript = topologicalSort(
    javascript.filter(dependsOnApi),
  );

  return [
    ...baseJavascript,
    ...bindings,
    ...topologicalSort(apiPackages),
    ...dependentJavascript,
  ];
}

function packageExists({ name, version }) {
  try {
    execFileSync("npm", ["view", `${name}@${version}`, "version"], {
      stdio: "ignore",
    });
    return true;
  } catch {
    return false;
  }
}

function publishPackage({ directory, manifest }, options) {
  const specifier = `${manifest.name}@${manifest.version}`;
  if (packageExists(manifest)) {
    console.log(`Skipping existing ${specifier}.`);
    return;
  }

  const arguments_ = ["publish", "--access", "public", "--no-git-checks"];
  if (options.tag) arguments_.push("--tag", options.tag);
  if (options.ignoreScripts) arguments_.push("--ignore-scripts");
  if (options.dryRun) arguments_.push("--dry-run");
  execFileSync("pnpm", arguments_, { cwd: directory, stdio: "inherit" });
}

function parseArguments(argv) {
  const [releaseDirectory, ...rest] = argv;
  if (!releaseDirectory || releaseDirectory.startsWith("-")) {
    throw new Error(
      "usage: publish-npm.mjs <release-directory> [--dry-run] [--ignore-scripts] [--tag <tag>] [--packages <dirs>]",
    );
  }

  const options = {
    releaseDirectory,
    dryRun: false,
    ignoreScripts: false,
    tag: null,
    packages: null,
  };

  for (let index = 0; index < rest.length; index += 1) {
    const token = rest[index];
    if (token === "--dry-run") {
      options.dryRun = true;
    } else if (token === "--ignore-scripts") {
      options.ignoreScripts = true;
    } else if (token === "--tag") {
      const value = rest[index + 1];
      if (!value || value.startsWith("-")) {
        throw new Error("missing value for --tag");
      }
      options.tag = value;
      index += 1;
    } else if (token === "--packages") {
      const value = rest[index + 1];
      if (!value || value.startsWith("-")) {
        throw new Error("missing value for --packages");
      }
      options.packages = parsePackageFilter(value);
      index += 1;
    } else {
      throw new Error(`unknown option: ${token}`);
    }
  }

  return options;
}

function main() {
  const options = parseArguments(process.argv.slice(2));
  const releaseRoot = path.resolve(repositoryRoot, options.releaseDirectory);
  for (const package_ of collectPackages(releaseRoot, options.packages)) {
    publishPackage(package_, options);
  }
}

try {
  main();
} catch (error) {
  console.error(
    `release-npm: ${error instanceof Error ? error.message : error}`
  );
  process.exit(1);
}
