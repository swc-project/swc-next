import { globSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const require = createRequire(
  new URL(
    "../../../npm/formatter-prettier-plugin/package.json",
    import.meta.url,
  ),
);
const prettier = require("prettier");
const fixtures = fileURLToPath(
  new URL("../fixtures/prettier/", import.meta.url),
);
const { version } = require(resolve(fixtures, "package.json"));
if (prettier.version !== version)
  throw new Error(
    `Prettier ${prettier.version} differs from fixtures (${version})`,
  );

const pins = readFileSync(
  new URL("../../../scripts/fixture-revisions.txt", import.meta.url),
  "utf8",
);
const [, revision] = pins.match(/^prettier \S+ ([a-f0-9]{40}) /m);
const parsers = new Set(
  (await prettier.getSupportInfo()).languages.flatMap(
    (language) => language.parsers,
  ),
);

// A snapshot can come from a later parser when the first one rejected the
// input. Prettier also tests babel-ts on TypeScript fixtures.
function snapshotParser(header, title, errors) {
  const candidates = JSON.parse(header.match(/^parsers: (.+)$/m)[1]);
  if (candidates[0].startsWith("__")) return;
  if (candidates.includes("typescript")) candidates.push("babel-ts");
  const parser = candidates.find(
    (name) => parsers.has(name) && !errors.has(`${title} format[${name}]`),
  );
  if (!parser) throw new Error(`No reference parser for ${title}`);
  return parser;
}

async function stabilize(input, options) {
  const seen = new Set();
  while (!seen.has(input) && seen.size < 10) {
    seen.add(input);
    const next = await prettier.format(input, options);
    if (next === input) return input;
    input = next;
  }
  // No reference exists for a cycle or a run that exceeds the pass limit.
  return null;
}

// Keep the original Jest keys, including the options and snapshot number.
// Fixture selection and SWC's supported option sets belong to the runner.
const root = resolve(fixtures, "tests/format");
const files = globSync(
  "{angular,css,graphql,html,js,json,jsx,less,markdown,mdx,scss,typescript,vue,yaml}/**/__snapshots__/format.test.js.snap",
  { cwd: root },
);
if (!files.length) throw new Error(`No Prettier snapshots under ${root}`);
const outputs = {};
for (const file of files.sort()) {
  const directory = dirname(dirname(file)).split(sep).join("/");
  const snapshots = readFileSync(resolve(root, file), "utf8");
  const errors = new Set();
  for (const [, key] of snapshots.matchAll(
    /^exports\[`(.+ format\[.+\]) \d+`\]/gm,
  ))
    errors.add(key);
  for (const entry of snapshots.split("\nexports[`").slice(1)) {
    // Selections have a numbered gutter. Diagnostics have no formatted text.
    const match = entry.match(
      /^(.*?) format (\d+)`\] = `\n=+options=+\n([\s\S]*?)\n=+input=+\n/,
    );
    if (!match) continue;
    const [, title, number, header] = match;
    if (
      /^(rangeStart|rangeEnd|cursorOffset|requirePragma|checkIgnorePragma|insertPragma):/m.test(
        header,
      )
    )
      continue;
    const parser = snapshotParser(header, title, errors);
    if (!parser) continue;
    const [name, json] = title.split(/ - (?=\{)/);
    const options = JSON.parse(json ?? "{}");
    if (options.printWidth === "Infinity") options.printWidth = Infinity;
    const filepath = resolve(root, directory, name);
    let first = entry
      .match(/\n=+output=+\n([\s\S]*)\n={80}\n`;/)[1]
      .replace(/\\([\\`$])/g, "$1");
    if (options.endOfLine) {
      first = first
        .replaceAll("<CR>\n", "\r")
        .replaceAll("<CRLF>\n", "\r\n")
        .replaceAll("<LF>\n", "\n");
    }
    const stable = await stabilize(first, { ...options, parser, filepath });
    if (stable !== first)
      outputs[`${directory}/${title} format ${number}`] = stable;
  }
}
writeFileSync(
  new URL("../snapshots/prettier-stable.json", import.meta.url),
  JSON.stringify({ version, revision, outputs }, null, 2) + "\n",
);
