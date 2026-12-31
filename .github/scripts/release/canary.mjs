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
const BASE_VERSION_PATTERN = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
const CANARY_VERSION_PATTERN =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)-canary-[0-9a-f]{7,}$/;
const SHA_PATTERN = /^[0-9a-f]{7,40}$/i;

const RUNTIME_DEPENDENCY_FIELDS = [
  "dependencies",
  "optionalDependencies",
  "peerDependencies",
];

function fail(message) {
  throw new Error(`release-canary: ${message}`);
}

function readJson(filePath) {
  return JSON.parse(fs.readFileSync(filePath, "utf8"));
}

function writeJson(filePath, value) {
  fs.writeFileSync(filePath, `${JSON.stringify(value, null, 2)}\n`);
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

export function formatCanaryVersion({ sha } = {}) {
  const rootManifest = readJson(path.join(repositoryRoot, "package.json"));
  const baseVersion = String(rootManifest.version ?? "").split("-")[0];
  const match = baseVersion.match(BASE_VERSION_PATTERN);
  if (!match) {
    fail(`unsupported base version in root package.json: ${rootManifest.version}`);
  }

  const [, major, minor, patch] = match;
  const nextPatch = `${major}.${minor}.${Number(patch) + 1}`;
  const resolvedSha = resolveCommitSha(sha);
  const version = `${nextPatch}-canary-${resolvedSha.slice(0, 7)}`;
  if (!CANARY_VERSION_PATTERN.test(version)) {
    fail(`generated invalid canary version: ${version}`);
  }
  return { version, sha: resolvedSha };
}

function validateCanaryVersion(version) {
  if (!version || !CANARY_VERSION_PATTERN.test(version)) {
    fail(`invalid canary version: ${version}`);
  }
}

function buildPlan({ packageSelector, sha, ref }) {
  const { version, sha: resolvedSha } = formatCanaryVersion({ sha });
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
      name: manifest.name,
      napiPackageName: manifest.napi?.packageName,
      wasmPackageName: manifest.wasm?.packageName,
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

function writeVersion(version, packageSelector) {
  validateCanaryVersion(version);
  const selected = resolveSelectedPackages(packageSelector);

  for (const { directory } of selected) {
    const packageRoot = path.join(repositoryRoot, directory);
    const manifestPath = path.join(packageRoot, "package.json");
    const manifest = readJson(manifestPath);
    const oldVersion = manifest.version;

    if (manifest.napi) {
      const bindingLoaderPath = path.join(packageRoot, "src-js", "binding.js");
      const original = fs.readFileSync(bindingLoaderPath, "utf8");
      const updated = original
        .replaceAll(
          `bindingPackageVersion !== '${oldVersion}'`,
          `bindingPackageVersion !== '${version}'`,
        )
        .replaceAll(
          `expected ${oldVersion} but got`,
          `expected ${version} but got`,
        );
      if (updated === original) {
        fail(
          `${path.relative(repositoryRoot, bindingLoaderPath)} does not contain version ${oldVersion}`,
        );
      }
      fs.writeFileSync(bindingLoaderPath, updated);
    }

    manifest.version = version;
    writeJson(manifestPath, manifest);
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
      ref: flags.ref,
    });
    if (flags["github-output"]) {
      writeGithubOutput(flags["github-output"], plan);
    }
    console.log(JSON.stringify(plan, null, 2));
  } else if (command === "write-version") {
    writeVersion(flags.version, flags.package ?? "all");
  } else {
    fail(
      "usage: canary.mjs plan [--package <pkg>] [--sha <sha>] [--ref <ref>] [--github-output <path>] | write-version --version <ver> [--package <pkg>]",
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
