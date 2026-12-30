// Selects the CodSpeed benchmarks that a pull request needs to run.
//
// Usage:
//   node .github/scripts/codspeed-changes.mjs [--base <ref>] [--all]
//
// The CodSpeed workflow measures the bench targets in TARGETS of the
// `benchmark` package. The script compares HEAD with the base ref (default
// `HEAD^1`, the base branch side of the merge commit that GitHub checks out for
// a pull request), and selects the targets that the change affects:
//
// - A change to the source of a target, or to a file that the target includes
//   with `include_str!` or `include_bytes!`, affects that target.
// - A change to a workspace package that a target uses affects that target. A
//   target uses the workspace packages that its source names, and their normal
//   and build dependencies. See cargo-changes.mjs for the rules, including the
//   rules for the root `Cargo.toml` and `Cargo.lock`.
// - A change to another file of the `benchmark` package, or to the
//   dependencies of the `benchmark` package, affects every target.
// - Changes to the toolchain, `.cargo/`, the change detection scripts, and the
//   CodSpeed workflow affect every target.
//
// Changes to files that cannot change the benchmark results do not select a
// target: Markdown files, and the `tests` directories of the crates. A file
// that a target includes is an exception: its change always affects the
// target, also when it is in a `tests` directory.
//
// `--all` selects every target. The CodSpeed workflow uses it for events other
// than `pull_request`, for example a push to `main`, so that CodSpeed has a
// full baseline for each commit of `main`.
//
// The script writes this output to `$GITHUB_OUTPUT`, or prints it when the
// variable is not set:
//   bench-args: The `--bench` arguments of cargo-codspeed for the selected
//   targets, or an empty string when no target is selected.

import { appendFileSync, readFileSync } from 'node:fs'
import { dirname, relative, resolve, sep } from 'node:path'
import { pathToFileURL } from 'node:url'

import { ROOT, changedPackages, readChanges, workspacePackages } from './cargo-changes.mjs'

const PACKAGE = 'benchmark'
export const TARGETS = ['parser', 'visit', 'semantic', 'minifier', 'codegen', 'formatter', 'css', 'graphql', 'json', 'markdown', 'markup', 'toml', 'yaml']

// Changes to these files can change the result of every benchmark.
const ALL_FILES = [
  '.github/workflows/codspeed.yml',
  '.github/scripts/codspeed-baseline.mjs',
  '.github/scripts/codspeed-changes.mjs',
  '.github/scripts/cargo-changes.mjs',
  'rust-toolchain',
  'rust-toolchain.toml',
]
const ALL_PREFIXES = ['.cargo/']

// Changed files that cannot change a benchmark result.
export const IGNORED = [/\.md$/, /^crates\/[^/]+\/tests\//]

const NOT_LIB = ['bin', 'bench', 'test', 'example', 'custom-build']

/**
 * Reads the source files and the workspace dependencies of each target of the
 * `benchmark` package. The package also has targets that CodSpeed does not
 * run, for example `type_strip` and the examples. A change to their files does
 * not affect the targets in TARGETS.
 *
 * @param {object[]} packages The workspace packages, from
 *   `workspacePackages` in cargo-changes.mjs.
 * @param {(target: object) => string} readSource Reads the source of a target.
 * @param {string} [root] The workspace root.
 * @returns {Map<string, { files: Set<string>, deps: Set<string> }>} For each
 *   target, by name: `files` are its source and the files that it includes,
 *   relative to the root. `deps` are the names of the workspace packages that
 *   it uses, directly or through normal and build dependencies.
 */
export function benchmarkTargets(packages, readSource, root = ROOT) {
  const rel = (path) => relative(root, path).split(sep).join('/')
  const byName = new Map(packages.map((pkg) => [pkg.name, pkg]))
  const pkg = byName.get(PACKAGE)
  if (!pkg) throw new Error(`The package ${PACKAGE} was not found`)
  const closure = (names) => {
    const seen = new Set()
    const stack = [...names]
    while (stack.length) {
      const name = stack.pop()
      if (seen.has(name)) continue
      seen.add(name)
      for (const dep of byName.get(name).dependencies) {
        if (dep.path && dep.kind !== 'dev' && byName.has(dep.name)) stack.push(dep.name)
      }
    }
    return seen
  }
  // The identifier that a target uses to name a workspace dependency.
  const ident = (dep) => {
    const lib = byName.get(dep.name).targets.find((target) => !target.kind.some((kind) => NOT_LIB.includes(kind)))
    return (dep.rename ?? lib?.name ?? dep.name).replaceAll('-', '_')
  }
  const workspaceDeps = pkg.dependencies.filter((dep) => dep.path && byName.has(dep.name))
  for (const name of TARGETS) {
    if (!pkg.targets.some((t) => t.name === name && t.kind.includes('bench'))) {
      throw new Error(`The package ${PACKAGE} has no bench target ${name}`)
    }
  }
  const targets = new Map()
  for (const target of pkg.targets) {
    const text = readSource(target)
    const includes = [...text.matchAll(/include_(?:str|bytes)!\s*\(\s*"([^"]+)"\s*\)/g)].map((match) =>
      rel(resolve(dirname(target.src_path), match[1])),
    )
    const direct = workspaceDeps.filter((dep) => new RegExp(`\\b${ident(dep)}\\b`).test(text)).map((dep) => dep.name)
    targets.set(target.name, { files: new Set([rel(target.src_path), ...includes]), deps: closure(direct) })
  }
  return targets
}

/**
 * Selects the targets to benchmark.
 *
 * @param {object} input
 * @param {string[]} input.files Changed file paths, relative to the root.
 * @param {object[]} input.packages The workspace packages, from
 *   `workspacePackages` in cargo-changes.mjs.
 * @param {Map<string, { files: Set<string>, deps: Set<string> }>}
 *   input.targets The targets, from `benchmarkTargets`.
 * @param {{ base: string, head: string }} [input.manifest] The root
 *   `Cargo.toml`, when it changed.
 * @param {{ base: string, head: string }} [input.lock] `Cargo.lock`, when it
 *   changed.
 * @param {boolean} [input.all] Select every target.
 * @param {(message: string) => void} [input.log]
 * @returns {string[]} The names of the targets to benchmark, in the order of
 *   TARGETS.
 */
export function selectBenchmarks({ files, packages, targets, manifest, lock, all = false, log = () => {} }) {
  if (all) return TARGETS

  const relevant = files.filter((file) => !IGNORED.some((pattern) => pattern.test(file)))
  const global = relevant.find((file) => ALL_FILES.includes(file) || ALL_PREFIXES.some((p) => file.startsWith(p)))
  if (global) {
    log(`Every benchmark is affected by ${global}`)
    return TARGETS
  }

  // The `benchmark` package has the files of every target, so this function
  // handles the changes in its directory. A change to a file that no target
  // uses, for example a shared module or the manifest, affects every target in
  // TARGETS.
  const pkg = packages.find((p) => p.name === PACKAGE)
  const used = new Set([...targets.values()].flatMap((target) => [...target.files]))
  const inPackage = (file) =>
    file.startsWith(`${pkg.dir}/`) &&
    !packages.some((p) => p !== pkg && p.dir.length > pkg.dir.length && file.startsWith(`${p.dir}/`))
  const own = relevant.filter(inPackage)
  const unused = own.find((file) => !used.has(file))
  if (unused) {
    log(`Every benchmark is affected by ${unused}`)
    return TARGETS
  }

  const result = changedPackages({ files: relevant.filter((file) => !inPackage(file)), packages, manifest, lock })
  if (result.all) {
    log(`Every benchmark is affected: ${result.all}`)
    return TARGETS
  }
  const ownDeps = result.changed.get(PACKAGE) ?? result.devChanged.get(PACKAGE)
  if (ownDeps) {
    log(`Every benchmark is affected by the dependencies of ${PACKAGE}: ${ownDeps}`)
    return TARGETS
  }

  return TARGETS.filter((name) => {
    const target = targets.get(name)
    // Compare with all changed files: a target can include a file of another
    // package, also a file that IGNORED matches.
    const file = files.find((f) => target.files.has(f))
    const dep = [...target.deps].sort().find((d) => result.changed.has(d))
    const cause = file ?? (dep && `${dep} (${result.changed.get(dep)})`)
    log(cause ? `${name}: affected by ${cause}` : `${name}: not affected`)
    return Boolean(cause)
  })
}

function parseArgs(argv) {
  const options = { base: 'HEAD^1', all: false }
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--all') {
      options.all = true
    } else if (argv[i] === '--base' && i + 1 < argv.length) {
      options.base = argv[++i]
    } else {
      throw new Error(`Unknown argument: ${argv[i]}`)
    }
  }
  return options
}

function main() {
  const options = parseArgs(process.argv.slice(2))
  const packages = workspacePackages()
  const targets = benchmarkTargets(packages, (target) => readFileSync(target.src_path, 'utf8'))
  let changes = { files: [] }
  if (!options.all) {
    changes = readChanges(options.base)
    console.log(`Changed files:\n${changes.files.map((file) => `  ${file}`).join('\n') || '  (none)'}`)
  }

  const benches = selectBenchmarks({ ...changes, packages, targets, all: options.all, log: console.log })
  const line = `bench-args=${benches.map((name) => `--bench ${name}`).join(' ')}`
  console.log(`Outputs:\n  ${line}`)
  if (process.env.GITHUB_OUTPUT) {
    appendFileSync(process.env.GITHUB_OUTPUT, `${line}\n`)
  }
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  main()
}
