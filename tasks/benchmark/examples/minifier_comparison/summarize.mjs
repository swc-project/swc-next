// Summarizes the report of the minifier_comparison example: total raw, gzip,
// and Brotli sizes of each minifier's output, total minify times, errors, the
// number of unstable SWC Next outputs, and the inputs where the SWC Next
// output is largest compared to swc.
//
// node tasks/benchmark/examples/minifier_comparison/summarize.mjs <out-dir> [count]

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { brotliCompressSync, constants, gzipSync } from 'node:zlib';

const [outDir, count = '30'] = process.argv.slice(2);
const report = JSON.parse(readFileSync(join(outDir, 'report.json'), 'utf8'));
const names = ['next', 'swc'];

function sizes(name, index) {
  const code = readFileSync(join(outDir, name, `${index}.js`));
  return {
    raw: code.length,
    gzip: gzipSync(code, { level: 9 }).length,
    brotli: brotliCompressSync(code, {
      params: { [constants.BROTLI_PARAM_QUALITY]: 11 },
    }).length,
  };
}

const totals = Object.fromEntries(
  names.map((name) => [name, { raw: 0, gzip: 0, brotli: 0, time: 0, errors: [] }]),
);
let input = 0;
const rows = [];
for (const entry of report) {
  // Compare only the inputs that both minifiers handle.
  const failed = names.filter((name) => entry[name].error !== null);
  for (const name of failed) {
    totals[name].errors.push(`${entry.input}: ${entry[name].error}`);
  }
  if (failed.length > 0) continue;
  input += entry.size;
  const row = { input: entry.input, size: entry.size };
  for (const name of names) {
    const s = sizes(name, entry.index);
    row[name] = s;
    totals[name].raw += s.raw;
    totals[name].gzip += s.gzip;
    totals[name].brotli += s.brotli;
    totals[name].time += entry[name].time;
  }
  rows.push(row);
}

const unstable = report.filter((entry) => entry.unstable).map((entry) => entry.input);
const pct = (a, b) => `${(((a - b) / b) * 100).toFixed(2)}%`;
console.log(`Inputs compared: ${rows.length}/${report.length}, ${input} bytes`);
console.log('| minifier | raw | gzip | brotli | minify time (s) | errors |');
console.log('| --- | ---: | ---: | ---: | ---: | ---: |');
for (const name of names) {
  const t = totals[name];
  console.log(
    `| ${name} | ${t.raw} | ${t.gzip} | ${t.brotli} | ${t.time.toFixed(2)} | ${t.errors.length} |`,
  );
}
const n = totals.next;
const s = totals.swc;
console.log(
  `| next vs swc | ${pct(n.raw, s.raw)} | ${pct(n.gzip, s.gzip)} | ${pct(n.brotli, s.brotli)} | ${(s.time / n.time).toFixed(1)}x faster | |`,
);
const wins = rows.filter((r) => r.next.gzip < r.swc.gzip).length;
const losses = rows.filter((r) => r.next.gzip > r.swc.gzip).length;
console.log(`\nPer input (gzip): next smaller ${wins}, swc smaller ${losses}, equal ${rows.length - wins - losses}`);

console.log(`next outputs that change when minified again: ${unstable.length}`);

for (const name of names) {
  if (totals[name].errors.length === 0) continue;
  console.log(`\n${name} errors:`);
  for (const error of totals[name].errors) console.log(`- ${error}`);
}

console.log(`\nLargest gzip differences (next - swc):`);
rows.sort((a, b) => b.next.gzip - b.swc.gzip - (a.next.gzip - a.swc.gzip));
for (const r of rows.slice(0, Number(count))) {
  console.log(
    `${r.input}: raw ${r.next.raw - r.swc.raw} (${pct(r.next.raw, r.swc.raw)}), gzip ${r.next.gzip - r.swc.gzip} (${pct(r.next.gzip, r.swc.gzip)})`,
  );
}
