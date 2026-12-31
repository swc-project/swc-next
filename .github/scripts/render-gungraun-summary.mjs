#!/usr/bin/env node

import { readdir, readFile, stat } from "node:fs/promises";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const changeThresholdPercent = 0.1;
const countFormatter = new Intl.NumberFormat("en-US");
const changeFormatter = new Intl.NumberFormat("en-US", {
  maximumFractionDigits: 3,
  useGrouping: false,
});

function hasOwn(value, key) {
  return Object.prototype.hasOwnProperty.call(value, key);
}

function parseDiff(value) {
  if (value === "inf") {
    return Number.POSITIVE_INFINITY;
  }
  if (value === "-inf") {
    return Number.NEGATIVE_INFINITY;
  }

  const parsed = Number(value);
  if (Number.isNaN(parsed)) {
    throw new Error(`Invalid instruction difference: ${value}`);
  }
  return parsed;
}

function benchmarkName(summary) {
  const segments = summary.module_path.split("::");
  const functionName = summary.function_name ?? segments.at(-1);
  const groupName = segments.at(-2);

  if (!groupName || groupName === functionName) {
    return functionName;
  }
  return `${groupName}::${functionName}`;
}

function integerMetricValue(value, name, side, benchmark) {
  if (!Number.isSafeInteger(value) || value < 0) {
    throw new Error(`Invalid ${side} ${name} value for ${benchmark}`);
  }
  return value;
}

function metricComparison(metrics, event, name, benchmark) {
  const metric = metrics?.[event];
  const values = metric?.values;
  if (!values || typeof values !== "object") {
    throw new Error(`Missing ${name} values for ${benchmark}`);
  }

  if (hasOwn(values, "new") && hasOwn(values, "old")) {
    const compareValue = integerMetricValue(values.new, name, "compare", benchmark);
    const baseValue = integerMetricValue(values.old, name, "base", benchmark);
    return {
      compareValue,
      baseValue,
      comparison: "both",
      change: parseDiff(String(metric.change?.diff_pct)),
    };
  }

  if (hasOwn(values, "new")) {
    const compareValue = integerMetricValue(values.new, name, "compare", benchmark);
    return {
      compareValue,
      baseValue: null,
      comparison: "new",
      change: null,
    };
  }

  if (hasOwn(values, "old")) {
    const baseValue = integerMetricValue(values.old, name, "base", benchmark);
    return {
      compareValue: null,
      baseValue,
      comparison: "removed",
      change: null,
    };
  }

  throw new Error(`Unsupported ${name} values for ${benchmark}`);
}

function allocationMetrics(snapshot, key, part, side) {
  if (!snapshot) return null;
  const sample = snapshot[key];
  const metrics = part == null ? sample?.total : sample?.parts?.[part - 1];
  if (!metrics) {
    throw new Error(`Missing ${side} allocation metrics for ${key}`);
  }
  for (const name of ["heap_allocs", "arena_allocs", "heap_peak_growth"]) {
    integerMetricValue(metrics[name], name, side, key);
  }
  return metrics;
}

function summaryRows(summary, allocations) {
  if (String(summary.version) !== "7") {
    throw new Error(
      `Unsupported Gungraun summary schema version: ${summary.version}`,
    );
  }
  if (!Array.isArray(summary.profiles)) {
    throw new Error("Gungraun summary is missing profiles");
  }

  const benchmark = benchmarkName(summary);
  const callgrind = summary.profiles.find(
    (profile) => profile.tool === "Callgrind",
  );
  const profile = callgrind?.data;
  if (!profile || !Array.isArray(profile.parts)) {
    throw new Error(`Missing Callgrind profile for ${benchmark}`);
  }

  const caseName = summary.id ?? summary.details ?? "default";
  const key = `${benchmark}::${caseName}`;
  const row = (label, metrics, part) => {
    const instructions = metricComparison(
      metrics,
      "Ir",
      "instruction count",
      benchmark,
    );
    return {
      benchmark,
      caseName: label ? `${caseName}/${label}` : caseName,
      compareInstructions: instructions.compareValue,
      baseInstructions: instructions.baseValue,
      comparison: instructions.comparison,
      change: instructions.change,
      head:
        instructions.comparison === "removed"
          ? null
          : allocationMetrics(allocations.head, key, part, "compare"),
      base:
        instructions.comparison === "new"
          ? null
          : allocationMetrics(allocations.base, key, part, "base"),
    };
  };
  const total = profile.total?.metrics;
  if (profile.parts.length <= 1) {
    return [row(null, total)];
  }

  const parts = profile.parts.map((part) => {
    const info = part.tool_run.new ?? part.tool_run.old;
    return row(`Part ${info.part}`, part.metrics, info.part);
  });
  parts.push(row("Total", total));
  return parts;
}

function compareNames(left, right) {
  const leftKey = `${left.benchmark}\0${left.caseName}`;
  const rightKey = `${right.benchmark}\0${right.caseName}`;
  if (leftKey < rightKey) {
    return -1;
  }
  if (leftKey > rightKey) {
    return 1;
  }
  return 0;
}

function benchmarkGroup(row) {
  const segments = row.benchmark.split("::");
  return segments.at(-2) ?? "benchmarks";
}

function benchmarkLabel(row, includeBenchmark) {
  const segments = row.benchmark.split("::");
  const functionName = segments.at(-1).replace(/^bench_/, "");
  if (includeBenchmark && functionName !== benchmarkGroup(row)) {
    return `${functionName}/${row.caseName}`;
  }
  return row.caseName;
}

function groupTitle(group) {
  const title = group.replaceAll("_", " ");
  return title.charAt(0).toUpperCase() + title.slice(1);
}

function escapeTableCell(value) {
  return String(value)
    .replaceAll("\\", "/")
    .replaceAll("|", "\\|")
    .replaceAll("`", "'")
    .replace(/\s+/g, " ")
    .trim();
}

function formatChange(row) {
  if (row.comparison === "new") {
    return "New";
  }
  if (row.comparison === "removed") {
    return "Removed";
  }
  if (changeFormatter.format(Math.abs(row.change)) === "0") {
    return "0% ⚪";
  }

  const marker = row.inconclusive ? "⚪" : row.change < 0 ? "🟢" : "🔴";
  if (!Number.isFinite(row.change)) {
    const change = row.change < 0 ? "−∞" : "+∞";
    return `${change}% ${marker}`;
  }
  return `${formatSignedShort(row.change)}% ${marker}`;
}

function formatSignedShort(value) {
  const sign = value < 0 ? "−" : "+";
  return `${sign}${changeFormatter.format(Math.abs(value))}`;
}

function formatInstructionCount(value) {
  return value === null
    ? "—"
    : countFormatter.format(Math.trunc(value / 1_000));
}

function formatPair(left, right, formatter) {
  return `${formatter(left)} / ${formatter(right)}`;
}

function formatCount(value) {
  return value == null ? "—" : countFormatter.format(value);
}

function allocationChange(row, metric) {
  if (!row.head || !row.base) return null;
  const head = row.head[metric];
  const base = row.base[metric];
  if (head === base) return 0;
  // Treat an increase from zero like an infinite instruction count change.
  return base === 0 ? Infinity : ((head - base) / base) * 100;
}

function formatAllocations(row, metric) {
  const head = row.head?.[metric];
  const base = row.base?.[metric];
  if (head === base) return formatCount(head);
  const pair = formatPair(head, base, formatCount);
  const percent = allocationChange(row, metric);
  if (!Number.isFinite(percent)) return pair;
  if (changeFormatter.format(Math.abs(percent)) === "0") return pair;
  return `${pair} (${formatSignedShort(percent)}%)`;
}

function renderPeaks(rows, hasBaseline) {
  const changes = [];
  for (const row of rows) {
    const head = row.head?.heap_peak_growth;
    const base = row.base?.heap_peak_growth;
    if (head == null || head === base || (hasBaseline && base == null)) continue;
    if (!hasBaseline && head === 0) continue;
    const name = `${benchmarkGroup(row)}/${benchmarkLabel(row, true)}`;
    const delta = base == null ? null : head - base;
    changes.push({ name, head, base, delta });
  }
  const lines = [
    "### Peak heap growth",
    "",
    "Peak live heap bytes above the start of each measurement, excluding arena backing chunks.",
    "",
  ];
  if (!hasBaseline) {
    lines.push(
      "No allocation baseline is available. Showing nonzero compare values.",
      "",
    );
  }
  if (!changes.length) {
    lines.push(
      hasBaseline ? "No peak changes in matched cases." : "All measured peaks were zero.",
    );
    return lines.join("\n");
  }

  changes.sort(
    (a, b) => Math.abs(b.delta ?? b.head) - Math.abs(a.delta ?? a.head),
  );
  // Keep the combined PR comment short even when most cases change.
  const limit = 20;
  lines.push(
    "| Benchmark | Compare (B) | Base (B) | Δ (B) |",
    "| --- | ---: | ---: | ---: |",
  );
  for (const { name, head, base, delta } of changes.slice(0, limit)) {
    const change = delta == null ? "—" : formatSignedShort(delta);
    lines.push(
      `| \`${escapeTableCell(name)}\` | ${formatCount(head)} | ${formatCount(base)} | ${change} |`,
    );
  }
  if (changes.length > limit) {
    lines.push(
      "",
      `Showing ${limit} of ${changes.length} rows. Full measurements are in the artifact.`,
    );
  }
  return lines.join("\n");
}

function groupRows(rows) {
  const groups = new Map();
  for (const row of rows) {
    const group = benchmarkGroup(row);
    const groupRows = groups.get(group) ?? [];
    groupRows.push(row);
    groups.set(group, groupRows);
  }
  return groups;
}

function absoluteInstructionDelta(row) {
  if (row.comparison !== "both") return 0;
  return Math.abs(row.compareInstructions - row.baseInstructions);
}

function belowThreshold(row) {
  // New and removed cases have no percentage to compare with the threshold.
  if (row.comparison !== "both") return false;
  return (
    Math.abs(row.change) < changeThresholdPercent &&
    Math.abs(allocationChange(row, "heap_allocs") ?? 0) < changeThresholdPercent &&
    Math.abs(allocationChange(row, "arena_allocs") ?? 0) < changeThresholdPercent
  );
}

export function renderGroupTable(group, rows) {
  const benchmarkCount = new Set(rows.map((row) => row.benchmark)).size;
  const includeBenchmark = benchmarkCount > 1;
  const allocations = rows.some((row) => row.head || row.base);
  const columns = ["Benchmark", "Ir (K)", "Change"];
  if (allocations) columns.push("Heap allocs", "Arena allocs");
  const header = [
    `| ${columns.join(" | ")} |`,
    `| --- |${" ---: |".repeat(columns.length - 1)}`,
  ];

  const main = [];
  const folded = [];
  const sorted = [...rows].sort(
    (a, b) =>
      absoluteInstructionDelta(b) - absoluteInstructionDelta(a) ||
      compareNames(a, b),
  );
  for (const row of sorted) {
    const label = escapeTableCell(benchmarkLabel(row, includeBenchmark));
    const instructions = formatPair(
      row.compareInstructions,
      row.baseInstructions,
      formatInstructionCount,
    );
    let line = `| \`${label}\` | ${instructions} | ${formatChange(row)} |`;
    if (allocations) {
      line += ` ${formatAllocations(row, "heap_allocs")} | ${formatAllocations(row, "arena_allocs")} |`;
    }
    if (belowThreshold(row)) {
      folded.push(line);
    } else {
      main.push(line);
    }
  }

  const lines = [`##### ${groupTitle(group)}`, ""];
  if (main.length) {
    lines.push(...header, ...main);
    if (folded.length) lines.push(`|${" ... |".repeat(columns.length)}`);
    lines.push("");
  }
  if (folded.length) {
    const count = `${folded.length} ${folded.length === 1 ? "row" : "rows"}`;
    lines.push(
      "<details>",
      `<summary>${count} below ${changeThresholdPercent}%</summary>`,
      "",
      ...header,
      ...folded,
      "",
      "</details>",
      "",
    );
  }
  return lines.join("\n");
}

export function parseSummaries(input) {
  const trimmed = input.trim();
  if (!trimmed) {
    return [];
  }

  if (trimmed.startsWith("[")) {
    const summaries = JSON.parse(trimmed);
    if (!Array.isArray(summaries)) {
      throw new Error("Expected an array of Gungraun summaries");
    }
    return summaries;
  }

  if (!trimmed.includes("\n")) {
    return [JSON.parse(trimmed)];
  }

  return trimmed.split(/\r?\n/).map((line, index) => {
    try {
      return JSON.parse(line);
    } catch (error) {
      throw new Error(
        `Invalid Gungraun JSON on line ${index + 1}: ${error.message}`,
      );
    }
  });
}

export async function loadSummaries(inputPath) {
  const inputStat = await stat(inputPath);
  if (inputStat.isFile()) {
    const input = await readFile(inputPath, "utf8");
    return parseSummaries(input);
  }
  if (!inputStat.isDirectory()) {
    throw new Error(`Expected a file or directory: ${inputPath}`);
  }

  const summaries = [];
  const directories = [inputPath];
  for (let index = 0; index < directories.length; index += 1) {
    const directory = directories[index];
    const entries = await readdir(directory, { withFileTypes: true });
    entries.sort((left, right) => left.name.localeCompare(right.name));

    for (const entry of entries) {
      const path = join(directory, entry.name);
      if (entry.isDirectory()) {
        directories.push(path);
      } else if (entry.isFile() && entry.name === "summary.json") {
        const input = await readFile(path, "utf8");
        summaries.push(...parseSummaries(input));
      }
    }
  }
  return summaries;
}

export function renderSummary(summaries, allocations = {}) {
  const rows = summaries
    .flatMap((summary) => summaryRows(summary, allocations))
    .sort(compareNames);
  if (rows.length === 0) {
    throw new Error("No Callgrind comparisons to summarize");
  }

  const groups = groupRows(rows);
  const tables = Array.from(groups, ([group, rowsInGroup]) =>
    renderGroupTable(group, rowsInGroup),
  ).join("\n");

  return [
    "### Benchmark changes",
    "",
    `Each table is sorted by absolute instruction count difference, largest first. Rows are collapsed when all available count changes are below ${changeThresholdPercent}%.`,
    "",
    "Callgrind instructions (Ir) are truncated to whole thousands. Change shows the instruction difference. Multi-part profiles include a Total. A dash marks a missing measurement. 🟢 improvement, 🔴 regression, ⚪ unchanged.",
    "",
    ...(allocations.head ? [
      "Allocation counts exclude reallocations. Heap counts also exclude arena backing chunks. Unchanged counts are shown once.",
      "",
    ] : []),
    tables,
    ...(allocations.head ? [renderPeaks(rows, Boolean(allocations.base)), ""] : []),
  ].join("\n");
}

export function renderFailureSummary(message) {
  const safeMessage = String(message ?? "")
    .replaceAll("`", "'")
    .replace(/\s+/g, " ")
    .trim();
  const detail = safeMessage ? ` Renderer error: ${safeMessage}` : "";
  return [
    "### Benchmark changes",
    "",
    `⚠️ **The comparison summary could not be generated.** See the workflow log.${detail}`,
    "",
  ].join("\n");
}

async function loadSnapshot(directory, revision) {
  try {
    const path = join(directory, `allocations-${revision}.json`);
    return JSON.parse(await readFile(path, "utf8"));
  } catch (error) {
    if (error.code === "ENOENT") return null;
    throw error;
  }
}

async function main() {
  const [, , inputPath, allocationDir] = process.argv;
  if (!inputPath) {
    throw new Error(
      "Usage: render-gungraun-summary.mjs <summary path> [allocation directory]",
    );
  }

  const summaries = await loadSummaries(inputPath);
  if (summaries.length === 0) {
    throw new Error("No Gungraun summary files found");
  }
  const head = allocationDir && await loadSnapshot(allocationDir, "head");
  const base = head && await loadSnapshot(allocationDir, "base");
  process.stdout.write(renderSummary(summaries, { head, base }));
}

const entryPoint = process.argv[1]
  ? pathToFileURL(process.argv[1]).href
  : undefined;
if (import.meta.url === entryPoint) {
  main().catch((error) => {
    console.error(error);
    process.stdout.write(renderFailureSummary(error.message));
    process.exitCode = 1;
  });
}
