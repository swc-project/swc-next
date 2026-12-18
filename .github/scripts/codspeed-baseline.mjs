// Selects CodSpeed benchmarks for scheduled hourly runs on the default branch.
//
// Usage:
//   node .github/scripts/codspeed-baseline.mjs
//
// Scheduled runs refresh both the x86_64 and arm64 baselines at most once per
// hour, and skip when the branch has no benchmark-affecting commits since the
// latest complete baseline run (one where both x86_64 and arm64 succeeded).
//
// The script writes `bench-args` to `$GITHUB_OUTPUT`, or prints it when the
// variable is not set: an empty string skips both runners, and all targets in
// `TARGETS` refresh the full baseline on both architectures.

import { execFileSync, spawnSync } from 'node:child_process'
import { appendFileSync, readFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'

import { ROOT, readChanges, workspacePackages } from './cargo-changes.mjs'
import { TARGETS, benchmarkTargets, selectBenchmarks } from './codspeed-changes.mjs'

export const WORKFLOW_FILE = 'codspeed.yml'
export const REQUIRED_JOBS = ['Measure walltime (x86_64)', 'Measure walltime (arm64)']
const MAX_PAGES = 5
const PER_PAGE = 100
const MAX_JOB_LOOKUPS = 30

/**
 * Checks whether a workflow run's jobs include successful completions for every
 * required architecture baseline job.
 *
 * @param {object[]} jobs Job objects from GitHub Actions REST API.
 * @returns {boolean}
 */
export function hasCompleteBaselineJobs(jobs) {
  const byName = new Map(jobs.map((job) => [job.name, job.conclusion]))
  return REQUIRED_JOBS.every((name) => byName.get(name) === 'success')
}

function runDurationMs(run) {
  const start = Date.parse(run.run_started_at ?? run.created_at ?? '')
  const end = Date.parse(run.updated_at ?? '')
  return Number.isFinite(start) && Number.isFinite(end) && end >= start ? end - start : 0
}

/**
 * Finds the latest commit SHA on the branch that has a complete baseline run
 * (both x86_64 and arm64 jobs succeeded).
 *
 * @param {object} input
 * @param {object[]} input.runs Completed `schedule` and `workflow_dispatch` runs on the branch.
 * @param {number} [input.currentRunId] Current workflow run ID to exclude.
 * @param {(runId: number) => Promise<object[]>} input.fetchJobs Fetches jobs for a run ID.
 * @param {number} [input.maxJobLookups] Maximum number of `/jobs` API calls.
 * @returns {Promise<{ sha: string, runId: number } | null>}
 */
export async function findLatestCompleteBaseline({
  runs,
  currentRunId,
  fetchJobs,
  maxJobLookups = MAX_JOB_LOOKUPS,
}) {
  const groups = new Map()
  for (const run of runs) {
    if (run.id === currentRunId) continue
    if (run.conclusion !== 'success') continue
    if (!run.head_sha) continue
    let group = groups.get(run.head_sha)
    if (!group) {
      group = { sha: run.head_sha, latestCreatedAt: run.created_at ?? '', dispatch: [], schedule: [] }
      groups.set(run.head_sha, group)
    } else if ((run.created_at ?? '') > group.latestCreatedAt) {
      group.latestCreatedAt = run.created_at ?? ''
    }
    if (run.event === 'workflow_dispatch') {
      group.dispatch.push(run)
    } else if (run.event === 'schedule') {
      group.schedule.push(run)
    }
  }

  const ordered = [...groups.values()].sort((a, b) => b.latestCreatedAt.localeCompare(a.latestCreatedAt))
  let lookups = 0
  for (const group of ordered) {
    const dispatchRuns = [...group.dispatch].sort((a, b) => (b.created_at ?? '').localeCompare(a.created_at ?? ''))
    const scheduleByDuration = [...group.schedule].sort((a, b) => {
      const diff = runDurationMs(b) - runDurationMs(a)
      if (diff !== 0) return diff
      return (a.created_at ?? '').localeCompare(b.created_at ?? '')
    })
    const oldestSchedule = [...group.schedule].sort((a, b) => (a.created_at ?? '').localeCompare(b.created_at ?? ''))[0]
    const scheduleCandidates = scheduleByDuration.length > 0 ? [scheduleByDuration[0]] : []
    if (oldestSchedule && oldestSchedule.id !== scheduleCandidates[0]?.id) {
      scheduleCandidates.push(oldestSchedule)
    }
    const candidates = [...dispatchRuns, ...scheduleCandidates]

    for (const run of candidates) {
      if (lookups >= maxJobLookups) return null
      lookups += 1
      const jobs = await fetchJobs(run.id)
      if (hasCompleteBaselineJobs(jobs)) {
        return { sha: group.sha, runId: run.id }
      }
    }
  }
  return null
}

/**
 * Decides which benchmark targets a scheduled run should execute.
 *
 * @param {object} input
 * @param {string} input.headSha Current HEAD commit SHA.
 * @param {{ sha: string, runId: number } | null} input.baseline Latest complete baseline run, if any.
 * @param {(baseSha: string, headSha: string) => boolean} input.isAncestor Returns true when `baseSha` is an ancestor of `headSha`.
 * @param {(baseSha: string) => string[]} input.selectAffected Returns benchmark targets affected since `baseSha`.
 * @param {(message: string) => void} [input.log]
 * @returns {string[]}
 */
export function decideBaselineTargets({ headSha, baseline, isAncestor, selectAffected, log = () => {} }) {
  if (!baseline) {
    log('No previous complete x86_64 + arm64 baseline found; selecting every benchmark')
    return TARGETS
  }
  if (baseline.sha === headSha) {
    log(`Skipping scheduled run: ${headSha} already has a complete baseline (run #${baseline.runId})`)
    return []
  }
  if (!isAncestor(baseline.sha, headSha)) {
    log(`Previous baseline ${baseline.sha} (run #${baseline.runId}) is not an ancestor of ${headSha}; selecting every benchmark`)
    return TARGETS
  }
  const affected = selectAffected(baseline.sha)
  if (affected.length === 0) {
    log(`Skipping scheduled run: no benchmark-affecting changes in ${baseline.sha}..${headSha}`)
    return []
  }
  log(`Benchmark-affecting changes in ${baseline.sha}..${headSha} (${affected.join(', ')}); selecting every benchmark`)
  return TARGETS
}

async function githubJson(url, token) {
  const headers = {
    Accept: 'application/vnd.github+json',
    'X-GitHub-Api-Version': '2022-11-28',
    'User-Agent': 'swc-next-codspeed-baseline',
  }
  if (token) headers.Authorization = `Bearer ${token}`
  const response = await fetch(url, { headers })
  if (!response.ok) {
    const body = await response.text()
    throw new Error(`GitHub API ${response.status} for ${url}: ${body}`)
  }
  return response.json()
}

async function listCompletedRuns({ apiUrl, repository, branch, event, token }) {
  const runs = []
  for (let page = 1; page <= MAX_PAGES; page += 1) {
    const params = new URLSearchParams({
      branch,
      event,
      status: 'completed',
      per_page: String(PER_PAGE),
      page: String(page),
    })
    const url = `${apiUrl}/repos/${repository}/actions/workflows/${WORKFLOW_FILE}/runs?${params}`
    const data = await githubJson(url, token)
    const batch = data.workflow_runs ?? []
    runs.push(...batch)
    if (batch.length < PER_PAGE) break
  }
  return runs
}

function gitIsAncestor(baseSha, headSha, root = ROOT) {
  const result = spawnSync('git', ['merge-base', '--is-ancestor', baseSha, headSha], { cwd: root })
  return result.status === 0
}

async function main() {
  const repository = process.env.GITHUB_REPOSITORY
  if (!repository) throw new Error('GITHUB_REPOSITORY is required')
  const apiUrl = (process.env.GITHUB_API_URL || 'https://api.github.com').replace(/\/$/, '')
  const branch = process.env.GITHUB_REF_NAME || 'main'
  const token = process.env.GITHUB_TOKEN || ''
  const currentRunId = process.env.GITHUB_RUN_ID ? Number(process.env.GITHUB_RUN_ID) : undefined
  const headSha = execFileSync('git', ['rev-parse', 'HEAD'], { cwd: ROOT, encoding: 'utf8' }).trim()

  const [scheduleRuns, dispatchRuns] = await Promise.all([
    listCompletedRuns({ apiUrl, repository, branch, event: 'schedule', token }),
    listCompletedRuns({ apiUrl, repository, branch, event: 'workflow_dispatch', token }),
  ])

  const baseline = await findLatestCompleteBaseline({
    runs: [...scheduleRuns, ...dispatchRuns],
    currentRunId,
    fetchJobs: async (runId) => {
      const url = `${apiUrl}/repos/${repository}/actions/runs/${runId}/jobs?per_page=${PER_PAGE}`
      const data = await githubJson(url, token)
      return data.jobs ?? []
    },
  })

  const benches = decideBaselineTargets({
    headSha,
    baseline,
    isAncestor: (baseSha, targetSha) => gitIsAncestor(baseSha, targetSha),
    selectAffected: (baseSha) => {
      const packages = workspacePackages()
      const targets = benchmarkTargets(packages, (target) => readFileSync(target.src_path, 'utf8'))
      const changes = readChanges(baseSha)
      console.log(`Changed files since ${baseSha}:\n${changes.files.map((file) => `  ${file}`).join('\n') || '  (none)'}`)
      return selectBenchmarks({ ...changes, packages, targets, log: console.log })
    },
    log: console.log,
  })

  const line = `bench-args=${benches.map((name) => `--bench ${name}`).join(' ')}`
  console.log(`Outputs:\n  ${line}`)
  if (process.env.GITHUB_OUTPUT) {
    appendFileSync(process.env.GITHUB_OUTPUT, `${line}\n`)
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await main()
}
