// Finds the workspace packages that a change affects. The CodSpeed workflow
// uses this module through codspeed-changes.mjs.
//
// This is a copy of .github/scripts/cargo-changes.mjs in
// swc-project/anyfiles.
//
// A workspace package changes when:
//
// - A file in its directory changes.
// - The root `Cargo.toml` changes an entry of `[workspace.dependencies]` that
//   the package uses. A change to another part of the root `Cargo.toml`, for
//   example `[profile.*]` or `[workspace.package]`, affects every package.
// - `Cargo.lock` changes an external package that the package uses, directly
//   or through other external packages.
//
// A package is affected when it changed, or when a workspace package that it
// uses changed: a normal or build dependency, a dev-dependency, and their
// normal and build dependencies. These are the packages that `cargo build`,
// `cargo test`, and `cargo bench` of the package compile. `cargo metadata`
// gives the workspace dependency graph.
//
// A change to an external dependency that a package uses only as a
// dev-dependency, in `[workspace.dependencies]` or in `Cargo.lock`, affects
// only that package. The packages that use it do not compile its
// dev-dependencies.
//
// The module uses only the standard library of Node.js.

import { execFileSync } from 'node:child_process'
import { dirname, relative, resolve, sep } from 'node:path'

export const ROOT = resolve(import.meta.dirname, '..', '..')

// A TOML table header, `[a.b]` or `[[a.b]]`, on its own line.
const HEADER_RE = /^\s*(\[\[?)\s*([^\]]+?)\s*\]\]?\s*(?:#.*)?$/
// The first part of the key of a key/value pair: a bare or quoted key.
const KEY_RE = /^\s*("(?:[^"\\]|\\.)*"|'[^']*'|[A-Za-z0-9_-]+)\s*[.=]/

const unquote = (key) => (/^["']/.test(key) ? key.slice(1, -1) : key)
const isBlankOrComment = (line) => /^\s*(?:#.*)?$/.test(line)

/**
 * Splits a TOML document into its tables. The text before the first header
 * has the name `''`. An array of tables (`[[a]]`) gets the names `a[0]`,
 * `a[1]`, and so on. Blank lines and comment lines are removed.
 *
 * This reads the line structure that Cargo manifests and lockfiles use. It
 * does not parse every TOML document.
 *
 * @param {string} text
 * @returns {Map<string, string[]>} The lines of each table, by name.
 */
export function tomlTables(text) {
  const tables = new Map([['', []]])
  const counts = new Map()
  let current = tables.get('')
  for (const line of text.split(/\r?\n/)) {
    const header = HEADER_RE.exec(line)
    if (header) {
      let name = header[2].replace(/\s*\.\s*/g, '.')
      if (header[1] === '[[') {
        const index = counts.get(name) ?? 0
        counts.set(name, index + 1)
        name = `${name}[${index}]`
      }
      current = []
      tables.set(name, current)
    } else if (!isBlankOrComment(line)) {
      current.push(line.trimEnd())
    }
  }
  return tables
}

/**
 * Splits the lines of a table into its entries, by the first part of their
 * key. A line without a key, for example an element of a multi-line array,
 * belongs to the entry above it.
 *
 * @param {string[]} lines
 * @returns {Map<string, string>} The text of each entry, by key.
 */
function tableEntries(lines) {
  const entries = new Map()
  let key = ''
  for (const line of lines) {
    const match = KEY_RE.exec(line)
    if (match) key = unquote(match[1])
    entries.set(key, entries.has(key) ? `${entries.get(key)}\n${line}` : line)
  }
  return entries
}

const sameMap = (a, b) => a.size === b.size && [...a].every(([key, value]) => b.get(key) === value)

/**
 * Compares two versions of the root `Cargo.toml`.
 *
 * @param {string} base
 * @param {string} head
 * @returns {{ all: string | null, keys: Set<string> }} `all` is the reason why
 *   every package is affected, or null. `keys` are the changed keys of
 *   `[workspace.dependencies]`.
 */
export function changedWorkspaceDependencies(base, head) {
  const PREFIX = 'workspace.dependencies'
  const split = (text) => {
    const deps = new Map()
    const other = new Map()
    for (const [name, lines] of tomlTables(text)) {
      if (name === PREFIX) {
        for (const [key, entry] of tableEntries(lines)) deps.set(key, entry)
      } else if (name.startsWith(`${PREFIX}.`)) {
        // `[workspace.dependencies.foo]` or `[workspace.dependencies."foo"]`.
        const key = unquote(name.slice(PREFIX.length + 1))
        deps.set(key, `${deps.get(key) ?? ''}\n[${name}]\n${lines.join('\n')}`)
      } else {
        other.set(name, lines.join('\n'))
      }
    }
    return { deps, other }
  }
  const before = split(base)
  const after = split(head)
  for (const name of new Set([...before.other.keys(), ...after.other.keys()])) {
    if (before.other.get(name) !== after.other.get(name)) {
      return { all: `Cargo.toml changes ${name ? `[${name}]` : 'the keys before the first table'}`, keys: new Set() }
    }
  }
  const keys = new Set()
  for (const key of new Set([...before.deps.keys(), ...after.deps.keys()])) {
    if (before.deps.get(key) !== after.deps.get(key)) keys.add(key)
  }
  return { all: null, keys }
}

const STRING_RE = /^\s*"((?:[^"\\]|\\.)*)",?$/

/**
 * Parses a `Cargo.lock` file.
 *
 * @param {string} text
 * @returns {{ other: Map<string, string>, packages: object[] }} `other` is the
 *   text of the tables other than `[[package]]`. Each package has `name`,
 *   `version`, `source` (undefined for a path package), `fields` (the text of
 *   its other keys), and `dependencies` (the strings that name its
 *   dependencies).
 */
export function parseLockfile(text) {
  const other = new Map()
  const packages = []
  for (const [name, lines] of tomlTables(text)) {
    if (!name.startsWith('package[')) {
      other.set(name, lines.join('\n'))
      continue
    }
    const pkg = { fields: [], dependencies: [] }
    let inDependencies = false
    for (const line of lines) {
      if (inDependencies) {
        if (/^\s*\]\s*$/.test(line)) {
          inDependencies = false
          continue
        }
        const match = STRING_RE.exec(line)
        if (!match) throw new Error(`Cargo.lock: unexpected dependency line ${JSON.stringify(line)}`)
        pkg.dependencies.push(match[1])
        continue
      }
      if (/^dependencies\s*=\s*\[\s*$/.test(line)) {
        inDependencies = true
        continue
      }
      const field = /^(name|version|source)\s*=\s*"([^"]*)"$/.exec(line)
      if (field) {
        pkg[field[1]] = field[2]
      } else {
        pkg.fields.push(line)
      }
    }
    if (inDependencies || !pkg.name || !pkg.version) {
      throw new Error(`Cargo.lock: cannot read the package ${JSON.stringify(pkg.name ?? lines[0])}`)
    }
    pkg.fields = pkg.fields.join('\n')
    packages.push(pkg)
  }
  return { other, packages }
}

// The names of the external packages that a workspace package uses only as
// dev-dependencies.
function devOnlyDependencies(pkg) {
  const names = (kinds) => pkg.dependencies.filter((dep) => kinds.includes(dep.kind ?? null)).map((dep) => dep.name)
  const other = new Set(names([null, 'build']))
  return new Set(names(['dev']).filter((name) => !other.has(name)))
}

/**
 * Gives, for each workspace package in a lockfile, fingerprints of the
 * external packages that it uses, directly or through other external
 * packages: `normal` for its normal and build dependencies, and `dev` for
 * the dependencies that it uses only as dev-dependencies. The traversal stops
 * at workspace packages: the workspace dependency graph handles them.
 *
 * @param {ReturnType<typeof parseLockfile>} lock
 * @param {Map<string, Set<string>>} workspace The dev-only dependencies of each
 *   workspace package, by name.
 * @returns {Map<string, { normal: string, dev: string }>}
 */
function externalFingerprints(lock, workspace) {
  const id = (pkg) => `${pkg.name} ${pkg.version} ${pkg.source ?? '(path)'}`
  const isWorkspace = (pkg) => pkg.source === undefined && workspace.has(pkg.name)
  const byName = new Map()
  for (const pkg of lock.packages) byName.set(pkg.name, [...(byName.get(pkg.name) ?? []), pkg])
  // A dependency is `name`, `name version`, or `name version (source)`.
  const resolveDependency = (from, spec) => {
    const match = /^(\S+)(?: (\S+))?(?: \((.+)\))?$/.exec(spec)
    const candidates = (match && byName.get(match[1])) || []
    const found = candidates.filter(
      (pkg) => (!match[2] || pkg.version === match[2]) && (!match[3] || pkg.source === match[3]),
    )
    if (found.length !== 1) throw new Error(`Cargo.lock: cannot resolve the dependency ${spec} of ${from.name}`)
    return found[0]
  }
  const fingerprint = (roots) => {
    const lines = [`-> ${roots.map(id).sort().join(', ')}`]
    const seen = new Set()
    const stack = [...roots]
    while (stack.length) {
      const pkg = stack.pop()
      if (isWorkspace(pkg) || seen.has(id(pkg))) continue
      seen.add(id(pkg))
      const deps = pkg.dependencies.map((spec) => resolveDependency(pkg, spec))
      lines.push(`${id(pkg)} ${pkg.fields} -> ${deps.map(id).sort().join(', ')}`)
      stack.push(...deps)
    }
    return lines.sort().join('\n')
  }
  const fingerprints = new Map()
  for (const root of lock.packages.filter(isWorkspace)) {
    const devOnly = workspace.get(root.name)
    const deps = root.dependencies.map((spec) => resolveDependency(root, spec)).filter((dep) => !isWorkspace(dep))
    fingerprints.set(root.name, {
      normal: fingerprint(deps.filter((dep) => !devOnly.has(dep.name))),
      dev: fingerprint(deps.filter((dep) => devOnly.has(dep.name))),
    })
  }
  return fingerprints
}

/**
 * Compares two versions of `Cargo.lock`.
 *
 * @param {string} base
 * @param {string} head
 * @param {object[]} packages The workspace packages, from
 *   `workspacePackages`.
 * @returns {{ all: string | null, packages: Set<string>, devPackages:
 *   Set<string> }} `all` is the reason why every package is affected, or
 *   null. `packages` are the workspace packages whose normal or build
 *   dependencies changed. `devPackages` are the other workspace packages whose
 *   dev-only dependencies changed.
 */
export function changedLockPackages(base, head, packages) {
  const none = { packages: new Set(), devPackages: new Set() }
  const workspace = new Map(packages.map((pkg) => [pkg.name, devOnlyDependencies(pkg)]))
  let before
  let after
  try {
    before = parseLockfile(base)
    after = parseLockfile(head)
  } catch (error) {
    return { all: error.message, ...none }
  }
  if (!sameMap(before.other, after.other)) {
    return { all: 'Cargo.lock changes a table other than [[package]]', ...none }
  }
  let fingerprintsBefore
  let fingerprintsAfter
  try {
    fingerprintsBefore = externalFingerprints(before, workspace)
    fingerprintsAfter = externalFingerprints(after, workspace)
  } catch (error) {
    return { all: error.message, ...none }
  }
  const result = { all: null, packages: new Set(), devPackages: new Set() }
  for (const name of workspace.keys()) {
    const a = fingerprintsBefore.get(name)
    const b = fingerprintsAfter.get(name)
    if (a?.normal !== b?.normal) {
      result.packages.add(name)
    } else if (a?.dev !== b?.dev) {
      result.devPackages.add(name)
    }
  }
  return result
}

/**
 * Finds the workspace packages that changed.
 *
 * @param {object} input
 * @param {string[]} input.files Changed file paths, relative to the root.
 *   Remove the files that the caller ignores before the call.
 * @param {object[]} input.packages The workspace packages, from
 *   `workspacePackages`.
 * @param {{ base: string, head: string }} [input.manifest] The root
 *   `Cargo.toml`, when it changed.
 * @param {{ base: string, head: string }} [input.lock] `Cargo.lock`, when it
 *   changed.
 * @returns {{ all: string | null, changed: Map<string, string>, devChanged:
 *   Map<string, string> }} `all` is the reason why every package is affected,
 *   or null. `changed` gives the reason why each changed package changed, by
 *   name. `devChanged` gives the same for the packages whose dev-only
 *   dependencies changed: these changes do not affect the packages that use
 *   them.
 */
export function changedPackages({ files, packages, manifest, lock }) {
  const changed = new Map()
  const devChanged = new Map()
  const mark = (name, reason) => {
    if (!changed.has(name)) changed.set(name, reason)
  }
  const markDev = (name, reason) => {
    if (!devChanged.has(name)) devChanged.set(name, reason)
  }
  const owner = (file) => {
    let found = null
    for (const pkg of packages) {
      if (file.startsWith(`${pkg.dir}/`) && (!found || pkg.dir.length > found.dir.length)) found = pkg
    }
    return found
  }
  for (const file of files) {
    if (file === 'Cargo.toml' || file === 'Cargo.lock') continue
    const pkg = owner(file)
    if (pkg) mark(pkg.name, file)
  }
  if (files.includes('Cargo.toml')) {
    if (!manifest) throw new Error('The root Cargo.toml changed, but its versions were not given')
    const result = changedWorkspaceDependencies(manifest.base, manifest.head)
    if (result.all) return { all: result.all, changed, devChanged }
    for (const pkg of packages) {
      const uses = pkg.dependencies.filter((dep) => result.keys.has(dep.rename ?? dep.name))
      const normal = uses.find((dep) => dep.kind !== 'dev')
      if (normal) {
        mark(pkg.name, `Cargo.toml [workspace.dependencies] ${normal.rename ?? normal.name}`)
      } else if (uses.length) {
        markDev(pkg.name, `Cargo.toml [workspace.dependencies] ${uses[0].rename ?? uses[0].name}`)
      }
    }
  }
  if (files.includes('Cargo.lock')) {
    if (!lock) throw new Error('Cargo.lock changed, but its versions were not given')
    const result = changedLockPackages(lock.base, lock.head, packages)
    if (result.all) return { all: result.all, changed, devChanged }
    for (const name of result.packages) mark(name, 'Cargo.lock')
    for (const name of result.devPackages) markDev(name, 'Cargo.lock, dev-dependencies')
  }
  return { all: null, changed, devChanged }
}

/**
 * Finds the workspace packages that use a changed package.
 *
 * @param {object[]} packages The workspace packages, from
 *   `workspacePackages`.
 * @param {Map<string, string>} changed The changed packages, from
 *   `changedPackages`.
 * @param {Map<string, string>} [devChanged] The packages whose dev-only
 *   dependencies changed, from `changedPackages`.
 * @returns {Map<string, string>} The cause for each affected package, by
 *   name, for example
 *   `swc_next_ecma_parser (crates/swc_ecma_parser/src/lib.rs)`.
 */
export function affectedPackages(packages, changed, devChanged = new Map()) {
  const byName = new Map(packages.map((pkg) => [pkg.name, pkg]))
  const workspaceDeps = (pkg, kinds) =>
    pkg.dependencies
      .filter((dep) => dep.path && byName.has(dep.name) && kinds.includes(dep.kind ?? null))
      .map((dep) => dep.name)
  const closure = (names) => {
    const seen = new Set()
    const stack = [...names]
    while (stack.length) {
      const name = stack.pop()
      if (seen.has(name)) continue
      seen.add(name)
      stack.push(...workspaceDeps(byName.get(name), [null, 'build']))
    }
    return seen
  }
  const affected = new Map()
  for (const pkg of packages) {
    const cause = changed.has(pkg.name)
      ? pkg.name
      : [...closure([pkg.name, ...workspaceDeps(pkg, ['dev'])])].sort().find((name) => changed.has(name))
    if (cause !== undefined) {
      affected.set(pkg.name, `${cause} (${changed.get(cause)})`)
    } else if (devChanged.has(pkg.name)) {
      affected.set(pkg.name, `${pkg.name} (${devChanged.get(pkg.name)})`)
    }
  }
  return affected
}

const run = (exe, args, cwd) =>
  execFileSync(exe, args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 1 << 28 })

/**
 * Reads the workspace packages with `cargo metadata --no-deps`. This does not
 * resolve the dependencies, so it works with any Rust toolchain.
 *
 * @param {string} [root] The workspace root.
 * @returns {object[]} For each package: `name`, `dir` (relative to the root,
 *   with `/`), `manifestPath` (the same), `targets`, and `dependencies` (from
 *   `cargo metadata`: `name`, `rename`, `kind`, and `path` for a path
 *   dependency).
 */
export function workspacePackages(root = ROOT) {
  const metadata = JSON.parse(run('cargo', ['metadata', '--no-deps', '--format-version=1'], root))
  const members = new Set(metadata.workspace_members)
  const rel = (path) => relative(metadata.workspace_root, path).split(sep).join('/')
  return metadata.packages
    .filter((pkg) => members.has(pkg.id))
    .map((pkg) => ({
      name: pkg.name,
      dir: rel(dirname(pkg.manifest_path)),
      manifestPath: rel(pkg.manifest_path),
      targets: pkg.targets,
      dependencies: pkg.dependencies,
    }))
}

/**
 * Reads the files that changed between `base` and HEAD, and the two versions
 * of the root `Cargo.toml` and `Cargo.lock` when they changed. A moved file
 * gives both of its paths.
 *
 * @param {string} base
 * @param {string} [root] The repository root.
 * @returns {{ files: string[], manifest?: { base: string, head: string },
 *   lock?: { base: string, head: string } }}
 */
export function readChanges(base, root = ROOT) {
  const files = run('git', ['diff', '--no-renames', '--name-only', '-z', base, 'HEAD', '--'], root)
    .split('\0')
    .filter(Boolean)
  const versions = (file) => ({
    base: run('git', ['show', `${base}:${file}`], root),
    head: run('git', ['show', `HEAD:${file}`], root),
  })
  return {
    files,
    manifest: files.includes('Cargo.toml') ? versions('Cargo.toml') : undefined,
    lock: files.includes('Cargo.lock') ? versions('Cargo.lock') : undefined,
  }
}
