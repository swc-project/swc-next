import { utils } from "prettier/doc";
import { decodeBlocks } from "./embedded-records.js";
import { embedFrontMatter } from "./front-matter-printer.js";
import { applyRange } from "./range.js";

const maxEmbedDepth = 8;
export function embedsEnabled(options) {
  return (
    options.embeddedLanguageFormatting !== "off" &&
    (options.__swcEmbedDepth ?? 0) < maxEmbedDepth
  );
}

export function printWithEmbeds(
  doc,
  labelData,
  source,
  options,
  textToDoc,
  range,
  handlers,
) {
  if (!textToDoc || !labelData.length) return applyRange(doc, range, options);
  const decode = handlers?.decode ?? decodeBlocks;
  return substitute(
    doc,
    range,
    decode(labelData, source),
    options,
    textToDoc,
    handlers?.embed,
  );
}

async function substitute(doc, range, embeds, options, textToDoc, embedBlock) {
  const embedded = [];
  for (const block of embeds) {
    const embed = "opening" in block ? embedFrontMatter : embedBlock;
    embedded.push(await embed(block, options, textToDoc));
  }
  if (embedded.every((part) => part === undefined))
    return applyRange(doc, range, options);
  const withEmbeds = utils.mapDoc(doc, (part) =>
    part.type === "label" ? (embedded[part.label] ?? part.contents) : part,
  );
  return applyRange(withEmbeds, range, options);
}
