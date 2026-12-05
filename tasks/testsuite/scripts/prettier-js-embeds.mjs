import { once } from "node:events";
import { createRequire } from "node:module";
import { createInterface } from "node:readline";
import { encodeDoc } from "../../../packages/protocol/document.js";

const require = createRequire(
  new URL(
    "../../../npm/formatter-prettier-plugin/package.json",
    import.meta.url,
  ),
);
const prettier = require("prettier");
const { builders, utils } = require("prettier/doc");
const estreePlugin = require("prettier/plugins/estree");
const { estree } = estreePlugin.printers;
const parsers = {
  babel: require("prettier/plugins/babel").parsers.babel,
  typescript: require("prettier/plugins/typescript").parsers.typescript,
};
const plugins = [
  estreePlugin,
  ...["postcss", "graphql", "html", "markdown"].map((name) =>
    require(`prettier/plugins/${name}`),
  ),
];
const fixtureVersion = createRequire(import.meta.url)(
  "../fixtures/prettier/package.json",
).version;
if (prettier.version !== fixtureVersion)
  throw new Error(
    `Prettier ${prettier.version} differs from fixtures (${fixtureVersion})`,
  );

const slot = Symbol("Rust interpolation");
function encodeTemplate(site, doc) {
  if (!doc) return;
  site.layout =
    typeof doc === "string"
      ? "ordinary"
      : doc.label?.hug === false
        ? "separate"
        : "hug";
  const template = utils.mapDoc(doc, (part) =>
    part.type === "label" && part.label?.[slot] === undefined
      ? part.contents
      : part,
  );
  const { buffer, labels } = encodeDoc(template);
  site.document = Buffer.from(buffer).toString("base64");
  site.labels = labels.map((label) => label[slot]);
}

// Only guest Docs cross this boundary. The native host substitutes interpolation
// slots, chooses the parent frame and prints the complete JS document.
async function collect({ source, options, parser, filepath }) {
  const sites = new Map();
  const observer = {
    parsers: { [parser]: parsers[parser] },
    printers: {
      estree: {
        ...estree,
        embed(path, settings) {
          const { node } = path;
          if (node.type !== "TemplateLiteral") return;
          const render = estree.embed(path, settings);
          if (!render) return;
          const site = {
            raw: node.quasis.map((q) => q.value.raw),
            cooked: node.quasis.map((q) =>
              q.value.cooked?.isWellFormed() ? q.value.cooked : null,
            ),
          };
          sites.set(settings.locStart(node), site);
          if (typeof render !== "function") {
            encodeTemplate(site, render);
            return render;
          }
          return async (textToDoc, print, templatePath, options) => {
            const guestPath = {
              node,
              map(_printInterpolation, key) {
                if (key !== "expressions")
                  throw new Error(`Unexpected JS embed child ${key}`);
                // The official JS printer tracks comments even inside the interpolation.
                templatePath.map(print, key);
                return node.expressions.map((_, index) =>
                  builders.label({ [slot]: index }, ""),
                );
              },
            };
            // Nested JS in guest HTML shares the upstream HTML placeholder counter.
            const guestPlugins = options.plugins.filter(
              (plugin) => plugin !== observer,
            );
            const doc = await render(
              (text, child) => {
                site.parser = child.parser;
                return textToDoc(text, { ...child, plugins: guestPlugins });
              },
              print,
              guestPath,
              options,
            );
            encodeTemplate(site, doc);
            return doc;
          };
        },
      },
    },
  };
  await prettier.__debug.printToDoc(source, {
    ...options,
    filepath,
    parser,
    plugins: [...plugins, observer],
  });
  let previous = 0,
    byte = 0;
  return Array.from(sites.entries())
    .sort(([a], [b]) => a - b)
    .map(([start, site]) => {
      byte += Buffer.byteLength(source.slice(previous, start));
      previous = start;
      return { ...site, start: byte };
    });
}

const input = createInterface({ input: process.stdin, crlfDelay: Infinity });
for await (const line of input) {
  const result = await collect(JSON.parse(line));
  if (!process.stdout.write(`${JSON.stringify(result)}\n`))
    await once(process.stdout, "drain");
}
