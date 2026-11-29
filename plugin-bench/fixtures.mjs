import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { root } from "./build.mjs";

export const corpusPin = "d19099afeff64ecfb09133c06c1cb18c0d40887e";
export const upstream = "https://github.com/react-boilerplate/react-boilerplate";

function list(directory) {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const child = join(directory, entry.name);
    if (entry.isDirectory()) return entry.name === "tests" ? [] : list(child);
    return entry.isFile() && child.endsWith(".js") ? [child] : [];
  });
}

export function realCorpus() {
  const repo = resolve(process.env.SWC_PLUGIN_CORPUS || join(root, "target/transform-plugin-bench/corpus"));
  const head = execFileSync("git", ["rev-parse", "HEAD"], { cwd: repo, encoding: "utf8" }).trim();
  if (head !== corpusPin) throw new Error(`Expected corpus ${corpusPin}, found ${head}`);
  const app = "app";
  if (execFileSync("git", ["status", "--porcelain", "--", app], { cwd: repo, encoding: "utf8" }).trim()) {
    throw new Error("The source corpus has local changes");
  }
  const files = list(join(repo, app)).sort().map((path) => ({
    filename: relative(repo, path),
    source: readFileSync(path, "utf8"),
  }));
  return { files, head };
}

const sample = (name, source) => ({ filename: `${name}.jsx`, source });

export const edges = [
  sample("styled-boundaries", [
    'export const Before = css.div`before`;',
    'import css from "styled-components";',
    'import other from "other";',
    'const Café = css.div`color: red;`;',
    'export const Wrapped = css(Café).attrs({role: "button"})`margin: ${2}px;`;',
    'const Existing = css.div.withConfig({displayName: "Existing"})`padding: 0;`;',
    'const Computed = css["div"]`color: red;`;',
    'const Fake = other.div`nothing`;',
    'function inner(css) { const Shadow = css.div`shadow`; return Shadow; }',
  ].join("\n")),
  sample("react-boundaries", [
    'const el = <Item data-test-one={effect()} data-testid="x" data-Test-x="keep" data-test="keep" ns:data-testid="keep" {...props} title={<Nested data-test-inner data-testid="y" />}/>;',
    'const nested = <Page data-test-wrap={<Item data-test-inner />} />;',
  ].join("\n")),
  sample("env-boundaries", [
    'const mode = import.meta.env.MODE;',
    'const dev = import.meta["env"]["DEV"];',
    'const label = import.meta.env.PUBLIC_LABEL;',
    'const values = [import.meta.env.UNKNOWN, import.meta.env[key], foo.env.MODE, import.meta.env?.MODE, import.meta?.env.MODE];',
    'import.meta.env.MODE = "write"; import.meta.env.DEV++; delete import.meta.env.MODE;',
    'const value = (import.meta.env.MODE);',
    'const more = [import.meta.env["\\ud800"], import.meta.env.MODE?.length];',
    '({ x: import.meta.env.MODE } = source); for (import.meta.env.MODE of source) {}',
  ].join("\n")),
  sample("all-negative", 'const x = <A data-test={0} label="v" />; export const value = process.env.MODE;'),
  sample("chain", 'import styled from "styled-components"; export const App = styled.div`color:${import.meta.env.MODE};`; export const view = <App data-testid={import.meta.env.DEV} label={import.meta.env.PUBLIC_LABEL}/>;'),
];

function scaled(size) {
  return sample(`generated-${size}`, ['import st from "styled-components";', ...Array.from({ length: size }, (_, index) => [
    `export const Row${index} = st.div.attrs({ role: 'region' })\`color: \${import.meta.env.MODE}; margin:${index}px;\`;`,
    `export const view${index} = <Row${index} data-testid="row${index}" data-test-count={${index}} data-test="keep" title={import.meta.env.PUBLIC_LABEL} enabled={import.meta.env.DEV} />;`,
    `export const ignore${index} = [import.meta.env.UNKNOWN, process.env.MODE, fake.div\`not styled\`];`,
  ].join("\n"))].join("\n"));
}

export function scenarios(real) {
  const controlled = [...edges, ...[8, 32, 96].map(scaled)];
  return [
    { name: "styled-real", names: ["styled"], files: real.files },
    { name: "styled", names: ["styled"], files: controlled },
    { name: "react", names: ["react"], files: [...real.files, ...controlled] },
    { name: "env", names: ["env"], files: controlled },
    { name: "chain", names: ["styled", "react", "env"], files: controlled },
    { name: "empty", names: ["empty"], files: controlled },
  ];
}

export function fingerprint(files) {
  const hash = createHash("sha256");
  let bytes = 0;
  for (const { filename, source } of files) {
    hash.update(`${filename}\0${source}\0`);
    bytes += Buffer.byteLength(source);
  }
  return { bytes, files: files.length, sha256: hash.digest("hex") };
}
