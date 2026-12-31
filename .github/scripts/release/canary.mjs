#!/usr/bin/env node

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { jsPackages, npmPackages } from "./version.mjs";

const scriptDirectory = path.dirname(fileURLToPath(import.meta.url));
const repositoryRoot = path.resolve(scriptDirectory, "../../..");

const SCOPE = "@swc-next/";
const CANARY_PREFIX = "@swc-next/canary-";
const BASE_VERSION_PATTERN = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
const CANARY_VERSION_PATTERN =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)-canary\.\d{14}\.g[0-9a-f]{7,}$/;
const TIMESTAMP_PATTERN = /^\d{14}$/;
const SHA_PATTERN = /^[0-9a-f]{7,40}$/i;

const DEPENDENCY_FIELDS = [
  "dependencies",
  "optionalDependencies",
  "peerDependencies",
  "devDependencies",
];
const RUNTIME_DEPENDENCY_FIELDS = [
  "dependencies",
  "optionalDependencies",
  "peerDependencies",
];
const REWRITABLE_EXTENSIONS = [
  ".js",
  ".mjs",
  ".cjs",
  ".d.ts",
  ".d.mts",
  ".d.cts",
];
const SKIPPED_DIRECTORIES = new Set([
  "node_modules",
  "test",
  "tests",
  "examples",
  "target",
  "src",
]);

function fail(message) {
  throw new Error(`release-canary: ${message}`);
}

function readJson(filePath) {
  return JSON.parse(fs.readFileSync(filePath, "utf8"));
}

function writeJson(filePath, value) {
  fs.writeFileSync(filePath, `${JSON.stringify(value, null, 2)}\n`);
}

export function toCanaryName(name) {
  if (!name.startsWith(SCOPE)) {
    fail(`package name must start with ${SCOPE}: ${name}`);
  }
  if (name.startsWith(CANARY_PREFIX)) {
    fail(`package name already has canary prefix: ${name}`);
  }
  return `${CANARY_PREFIX}${name.slice(SCOPE.length)}`;
}

export function allPublishablePackages() {
  return [...npmPackages(), ...jsPackages()].sort((left, right) =>
    left.directory.localeCompare(right.directory),
  );
}

export function resolveSelectedPackages(selector = "all") {
  const all = allPublishablePackages();
  const normalized = selector.trim();
  if (!normalized || normalized === "all") {
    return all;
  }

  const byName = new Map(all.map((pkg) => [pkg.manifest.name, pkg]));
  const target = all.find(
    (pkg) =>
      pkg.manifest.name === normalized ||
      pkg.manifest.name === `${SCOPE}${normalized}` ||
      pkg.directory === normalized ||
      path.basename(pkg.directory) === normalized,
  );
  if (!target) {
    const valid = all
      .map((pkg) => pkg.manifest.name.replace(SCOPE, ""))
      .sort()
      .join(", ");
    fail(`unknown package "${selector}"; expected "all" or one of: ${valid}`);
  }

  const selected = new Map();
  const queue = [target];
  while (queue.length > 0) {
    const current = queue.shift();
    if (selected.has(current.directory)) continue;
    selected.set(current.directory, current);

    for (const field of RUNTIME_DEPENDENCY_FIELDS) {
      for (const dependency of Object.keys(current.manifest[field] ?? {})) {
        const workspaceDep = byName.get(dependency);
        if (workspaceDep && !selected.has(workspaceDep.directory)) {
          queue.push(workspaceDep);
        }
      }
    }
  }

  return [...selected.values()].sort((left, right) =>
    left.directory.localeCompare(right.directory),
  );
}

function formatUtcTimestamp(date = new Date()) {
  const pad = (value) => String(value).padStart(2, "0");
  return (
    String(date.getUTCFullYear()) +
    pad(date.getUTCMonth() + 1) +
    pad(date.getUTCDate()) +
    pad(date.getUTCHours()) +
    pad(date.getUTCMinutes()) +
    pad(date.getUTCSeconds())
  );
}

function resolveCommitSha(providedSha) {
  const sha = (
    providedSha ||
    execFileSync("git", ["rev-parse", "HEAD"], {
      cwd: repositoryRoot,
      encoding: "utf8",
    })
  )
    .trim()
    .toLowerCase();
  if (!SHA_PATTERN.test(sha)) {
    fail(`invalid git commit SHA: ${sha}`);
  }
  return sha;
}

export function formatCanaryVersion({ sha, timestamp } = {}) {
  const rootManifest = readJson(path.join(repositoryRoot, "package.json"));
  const baseVersion = String(rootManifest.version ?? "").split("-")[0];
  if (!BASE_VERSION_PATTERN.test(baseVersion)) {
    fail(`unsupported base version in root package.json: ${rootManifest.version}`);
  }

  const resolvedTimestamp = timestamp || formatUtcTimestamp();
  if (!TIMESTAMP_PATTERN.test(resolvedTimestamp)) {
    fail(`invalid UTC timestamp (expected YYYYMMDDHHmmss): ${resolvedTimestamp}`);
  }

  const resolvedSha = resolveCommitSha(sha);
  const version = `${baseVersion}-canary.${resolvedTimestamp}.g${resolvedSha.slice(0, 7)}`;
  if (!CANARY_VERSION_PATTERN.test(version)) {
    fail(`generated invalid canary version: ${version}`);
  }
  return { version, sha: resolvedSha, timestamp: resolvedTimestamp };
}

function validateCanaryVersion(version) {
  if (!version || !CANARY_VERSION_PATTERN.test(version)) {
    fail(`invalid canary version: ${version}`);
  }
}

function buildPlan({ packageSelector, sha, timestamp, ref }) {
  const { version, sha: resolvedSha } = formatCanaryVersion({ sha, timestamp });
  const selected = resolveSelectedPackages(packageSelector);
  const nativePackages = selected.filter(({ manifest }) => Boolean(manifest.napi));
  const wasmPackages = selected.filter(({ manifest }) => Boolean(manifest.wasm));
  const needsHelpersBuild = selected.some(
    ({ directory }) => directory === "packages/helpers",
  );
  const needsWalkerBuild = selected.some(
    ({ directory, manifest }) =>
      directory === "packages/walker" ||
      Object.keys(manifest.dependencies ?? {}).includes("@swc-next/walker"),
  );
  const checkoutRef =
    ref && ref.startsWith("refs/pull/") ? ref : resolvedSha;

  return {
    version,
    sha: resolvedSha,
    checkoutRef,
    packages: selected.map(({ directory }) => directory),
    nativePackages: nativePackages.map(({ directory }) => directory),
    wasmPackages: wasmPackages.map(({ directory }) => directory),
    hasNative: nativePackages.length > 0,
    hasWasm: wasmPackages.length > 0,
    needsHelpersBuild,
    needsWalkerBuild,
    published: selected.map(({ directory, manifest }) => ({
      directory,
      from: manifest.name,
      to: toCanaryName(manifest.name),
      napiPackageName: manifest.napi?.packageName
        ? toCanaryName(manifest.napi.packageName)
        : undefined,
      wasmPackageName: manifest.wasm?.packageName
        ? toCanaryName(manifest.wasm.packageName)
        : undefined,
    })),
  };
}

function writeGithubOutput(outputPath, plan) {
  const lines = [
    `version=${plan.version}`,
    `sha=${plan.sha}`,
    `checkout_ref=${plan.checkoutRef}`,
    `packages=${plan.packages.join(" ")}`,
    `native_packages=${plan.nativePackages.join(" ")}`,
    `wasm_packages=${plan.wasmPackages.join(" ")}`,
    `has_native=${plan.hasNative}`,
    `has_wasm=${plan.hasWasm}`,
    `needs_helpers_build=${plan.needsHelpersBuild}`,
    `needs_walker_build=${plan.needsWalkerBuild}`,
  ];
  fs.appendFileSync(outputPath, `${lines.join("\n")}\n`);
}

function writeWasmVersion(version, packageSelector) {
  validateCanaryVersion(version);
  const selected = resolveSelectedPackages(packageSelector).filter(
    ({ manifest }) => Boolean(manifest.wasm),
  );
  for (const { directory } of selected) {
    const manifestPath = path.join(repositoryRoot, directory, "package.json");
    const manifest = readJson(manifestPath);
    manifest.version = version;
    writeJson(manifestPath, manifest);
  }
}

function rewriteSpecifier(specifier, renameMap) {
  for (const [original, renamed] of renameMap) {
    if (specifier === original || specifier.startsWith(`${original}/`)) {
      return `${renamed}${specifier.slice(original.length)}`;
    }
  }
  return specifier;
}

function escapeRegExp(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function rewriteBindingLoader(filePath, {
  oldVersion,
  newVersion,
  oldNapiPackageName,
  newNapiPackageName,
  oldWasmPackageName,
  newWasmPackageName,
}) {
  const original = fs.readFileSync(filePath, "utf8");
  const versionLiteralPattern = new RegExp(
    `(["'])${escapeRegExp(oldVersion)}\\1`,
    "g",
  );
  const napiPackagePattern = new RegExp(
    `(["'])${escapeRegExp(oldNapiPackageName)}-`,
    "g",
  );

  let updated = original
    .replace(versionLiteralPattern, `$1${newVersion}$1`)
    .replaceAll(
      `expected ${oldVersion} but got`,
      `expected ${newVersion} but got`,
    );
  if (updated === original) {
    fail(
      `${path.relative(repositoryRoot, filePath)} does not contain version ${oldVersion}`,
    );
  }

  const beforeNapi = updated;
  updated = updated.replace(napiPackagePattern, `$1${newNapiPackageName}-`);
  if (updated === beforeNapi) {
    fail(
      `${path.relative(repositoryRoot, filePath)} does not contain binding package ${oldNapiPackageName}`,
    );
  }

  if (oldWasmPackageName && newWasmPackageName) {
    const wasmPackagePattern = new RegExp(
      `(["'])${escapeRegExp(oldWasmPackageName)}/binding\\1`,
      "g",
    );
    const beforeWasm = updated;
    updated = updated.replace(
      wasmPackagePattern,
      `$1${newWasmPackageName}/binding$1`,
    );
    if (updated === beforeWasm) {
      fail(
        `${path.relative(repositoryRoot, filePath)} does not contain wasm binding ${oldWasmPackageName}/binding`,
      );
    }
  }

  fs.writeFileSync(filePath, updated);
}

function walkRewritableFiles(directory, skipFiles, results = []) {
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const fullPath = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      if (SKIPPED_DIRECTORIES.has(entry.name)) continue;
      walkRewritableFiles(fullPath, skipFiles, results);
    } else if (
      entry.isFile() &&
      !skipFiles.has(fullPath) &&
      REWRITABLE_EXTENSIONS.some((ext) => entry.name.endsWith(ext))
    ) {
      results.push(fullPath);
    }
  }
  return results;
}

const QUOTED_SPECIFIER_PATTERN =
  /(["'])(@swc-next\/[a-z0-9-]+)((?:\/[^"'\s]*)?)\1/g;

function rewriteModuleSpecifiers(packageRoot, renameMap, skipFiles) {
  for (const filePath of walkRewritableFiles(packageRoot, skipFiles)) {
    const original = fs.readFileSync(filePath, "utf8");
    const updated = original.replace(
      QUOTED_SPECIFIER_PATTERN,
      (match, quote, packageName, subpath) => {
        const renamed = renameMap.get(packageName);
        if (!renamed) return match;
        return `${quote}${renamed}${subpath}${quote}`;
      },
    );
    if (updated !== original) {
      fs.writeFileSync(filePath, updated);
    }
  }
}

function prepareCanary(version, packageSelector) {
  validateCanaryVersion(version);
  const selected = resolveSelectedPackages(packageSelector);
  const renameMap = new Map(
    selected.map(({ manifest }) => [manifest.name, toCanaryName(manifest.name)]),
  );

  for (const { directory } of selected) {
    const packageRoot = path.join(repositoryRoot, directory);
    const manifestPath = path.join(packageRoot, "package.json");
    const manifest = readJson(manifestPath);

    const oldVersion = manifest.version;
    const oldNapiPackageName = manifest.napi?.packageName;
    const oldWasmPackageName = manifest.wasm?.packageName;

    manifest.name = renameMap.get(manifest.name);
    manifest.version = version;

    if (manifest.napi?.packageName) {
      manifest.napi.packageName = toCanaryName(manifest.napi.packageName);
    }
    if (manifest.wasm?.packageName) {
      manifest.wasm.packageName = toCanaryName(manifest.wasm.packageName);
    }
    if (Array.isArray(manifest.wasm?.reexports)) {
      manifest.wasm.reexports = manifest.wasm.reexports.map((specifier) =>
        rewriteSpecifier(specifier, renameMap),
      );
    }

    for (const field of DEPENDENCY_FIELDS) {
      if (!manifest[field]) continue;
      const rewritten = {};
      for (const [depName, depRange] of Object.entries(manifest[field])) {
        const renamedDep = renameMap.get(depName);
        if (renamedDep) {
          rewritten[renamedDep] =
            typeof depRange === "string" && depRange.startsWith("workspace:")
              ? version
              : depRange;
        } else {
          rewritten[depName] = depRange;
        }
      }
      manifest[field] = rewritten;
    }

    if (manifest.peerDependenciesMeta) {
      const rewrittenMeta = {};
      for (const [depName, meta] of Object.entries(
        manifest.peerDependenciesMeta,
      )) {
        rewrittenMeta[renameMap.get(depName) ?? depName] = meta;
      }
      manifest.peerDependenciesMeta = rewrittenMeta;
    }

    writeJson(manifestPath, manifest);

    const skipFiles = new Set();
    if (manifest.napi) {
      const loaderPaths = [
        path.join(packageRoot, "src-js", "binding.js"),
        path.join(packageRoot, "dist", "binding.js"),
      ];
      for (const loaderPath of loaderPaths) {
        if (fs.existsSync(loaderPath)) {
          skipFiles.add(loaderPath);
          rewriteBindingLoader(loaderPath, {
            oldVersion,
            newVersion: version,
            oldNapiPackageName,
            newNapiPackageName: manifest.napi.packageName,
            oldWasmPackageName,
            newWasmPackageName: manifest.wasm?.packageName,
          });
        }
      }
    }

    rewriteModuleSpecifiers(packageRoot, renameMap, skipFiles);
  }
}

function parseFlags(args) {
  const flags = {};
  for (let index = 0; index < args.length; index += 1) {
    const token = args[index];
    if (!token.startsWith("--")) {
      fail(`unexpected argument: ${token}`);
    }
    const key = token.slice(2);
    const value = args[index + 1];
    if (value === undefined || value.startsWith("--")) {
      fail(`missing value for --${key}`);
    }
    flags[key] = value;
    index += 1;
  }
  return flags;
}

function main() {
  const [command, ...rest] = process.argv.slice(2);
  const flags = parseFlags(rest);

  if (command === "plan") {
    const plan = buildPlan({
      packageSelector: flags.package ?? "all",
      sha: flags.sha,
      timestamp: flags.timestamp,
      ref: flags.ref,
    });
    if (flags["github-output"]) {
      writeGithubOutput(flags["github-output"], plan);
    }
    console.log(JSON.stringify(plan, null, 2));
  } else if (command === "write-wasm-version") {
    writeWasmVersion(flags.version, flags.package ?? "all");
  } else if (command === "prepare") {
    prepareCanary(flags.version, flags.package ?? "all");
  } else {
    fail(
      "usage: canary.mjs plan [--package <pkg>] [--sha <sha>] [--timestamp <ts>] [--ref <ref>] [--github-output <path>] | write-wasm-version --version <ver> [--package <pkg>] | prepare --version <ver> [--package <pkg>]",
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
