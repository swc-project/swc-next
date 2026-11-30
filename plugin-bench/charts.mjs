const engines = {
  baseline: { label: "No plugin", color: "#848D97" },
  js: { label: "JS", color: "#3A86FF" },
  native: { label: "Native", color: "#2DBD85" },
  wasm: { label: "Wasm", color: "#AC72E3" },
};

export const workloads = {
  "styled-real": "Styled-components (React Boilerplate)",
  styled: "Styled-components (controlled)",
  react: "React JSX attribute removal",
  env: "`import.meta.env` replacement",
  chain: "Three-plugin chain",
  empty: "Empty plugin",
  "styled-dashboard": "Styled-components (react-dashboard 24k)",
  "react-dashboard": "React JSX attribute removal (react-dashboard 24k)",
  "env-dashboard": "`import.meta.env` replacement (react-dashboard 24k)",
  "chain-dashboard": "Three-plugin chain (react-dashboard 24k)",
  "chain-raw-dashboard": "Three-plugin chain raw 0-edit (react-dashboard 24k)",
  "empty-dashboard": "Empty plugin (react-dashboard 24k)",
};

const metrics = {
  total: "Warm end-to-end · ms / corpus",
  stage: "Warm plugin routine · ms / corpus",
  business: "Warm plugin · ms / corpus",
  coldCorpus: "Cold end-to-end · ms / corpus",
};

const escape = text => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const fixed = value => value.toFixed(3);
const ratio = value => `${value.toFixed(2)}×`;

export function renderChart({ name, measurements }) {
  const title = workloads[name].replaceAll("`", "");
  const columns = Object.entries(metrics).map(([key, caption], index) => {
    const x = index % 2 * 320;
    const y = Math.floor(index / 2) * 138;
    const rows = Object.entries(engines).filter(([engine]) => measurements[engine][key]);
    const max = Math.max(...rows.map(([engine]) => measurements[engine][key].mean));
    return [
      `  <g transform="translate(${x} ${y})">`,
      `    <text class="heading" x="8" y="14">${escape(caption)}</text>`,
      ...rows.flatMap(([engine, { label, color }], row) => {
        const value = measurements[engine][key].mean;
        const center = 34 + row * 22;
        const width = Math.max(1, Math.round(value / max * 174));
        return [
          `    <text x="66" y="${center}" text-anchor="end">${label}</text>`,
          `    <rect x="74" y="${center - 8}" width="${width}" height="16" rx="4" fill="${color}"/>`,
          `    <text x="${80 + width}" y="${center}">${fixed(value)}</text>`,
        ];
      }),
      "  </g>",
    ].join("\n");
  });
  return [
    '<svg xmlns="http://www.w3.org/2000/svg" width="640" height="262" viewBox="0 0 640 262" role="img" aria-labelledby="title description">',
    `  <title id="title">${escape(title)}</title>`,
    '  <desc id="description">Mean latency; shorter is better. Each panel has its own linear scale.</desc>',
    "  <style>",
    '    text { font: 13px -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; fill: #727b85; dominant-baseline: central; font-variant-numeric: tabular-nums }',
    "    .heading { font-weight: 600 }",
    "    @media (prefers-color-scheme: dark) { text { fill: #a7b1bd } }",
    "  </style>",
    ...columns,
    "</svg>",
    "",
  ].join("\n");
}

export function renderResults(summaries, environment, sampleCount) {
  const lines = [
    `Measured ${environment.date.slice(0, 10)} (UTC) on macOS ${environment.macOS ?? environment.os} (${environment.arch}), ${environment.cpus}, ${environment.logicalCpuCount} logical CPUs, ${environment.ram / 1024 ** 3} GiB RAM; Node ${environment.node}, ${environment.rustc.split("\n")[0]}.`,
    "",
    `${sampleCount.toLocaleString("en-US")} samples. Values are arithmetic means in milliseconds per corpus. Cold end-to-end is the first full corpus pass in a fresh Node process; Warm end-to-end measures the same files after warmup. Both exclude process startup, binding import, and input loading. Lower is better. Each chart panel has its own scale.`,
  ];
  for (const { name, files, bytes, measurements } of summaries) {
    lines.push(
      "", `### ${workloads[name]}`, "",
      `**Corpus:** ${files} files, ${bytes.toLocaleString("en-US")} bytes.`, "",
      `![${workloads[name].replaceAll("`", "")} latency chart](results/charts/${name}.svg)`, "",
      "| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |",
      "| --- | ---: | ---: | ---: | ---: | ---: |",
    );
    for (const [engine, { label }] of Object.entries(engines)) {
      const { business, stage, total, coldCorpus, comparison } = measurements[engine];
      lines.push(`| ${label} | ${business ? fixed(business.mean) : "—"} | ${stage ? fixed(stage.mean) : "—"} | ${fixed(total.mean)} | ${ratio(comparison.total.nativeRatio)} | ${fixed(coldCorpus.mean)} |`);
    }
  }
  return lines.join("\n");
}
