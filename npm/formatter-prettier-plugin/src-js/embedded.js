import { utils } from "prettier/doc";
import { decodeEmbeddedBlocks } from "./markdown/format.js";
import { embedBlock } from "./markdown/fences.js";
import { applyRange, requestedRange } from "./range.js";

const maxEmbedDepth = 8;
export function embedsEnabled(options) {
  return (
    options.embeddedLanguageFormatting !== "off" &&
    (options.__swcEmbedDepth ?? 0) < maxEmbedDepth
  );
}

// Only whole files can have a deferred header. Rust validates the complete
// header and supplies its original text as the label's fallback.
export function frontMatterPrinter(render) {
  return {
    embed({ node }, options) {
      if (
        options[requestedRange] ||
        options.__swcCssTemplate ||
        options.__swcMarkupTemplate
      )
        return;
      if (!node.source.startsWith("---") && !node.source.startsWith("+++"))
        return;
      return (textToDoc) => render(node, options, textToDoc);
    },
    print({ node }, options) {
      return render(node, options);
    },
  };
}

export function printWithEmbeds(
  doc,
  labelData,
  source,
  options,
  textToDoc,
  range,
) {
  if (!textToDoc || !labelData.length) return applyRange(doc, range, options);
  return substitute(
    doc,
    range,
    decodeEmbeddedBlocks(labelData, source),
    options,
    textToDoc,
  );
}

async function substitute(doc, range, embeds, options, textToDoc) {
  const embedded = [];
  for (const block of embeds) {
    embedded.push(await embedBlock(block, options, textToDoc));
  }
  if (embedded.every((part) => part === undefined))
    return applyRange(doc, range, options);
  const withEmbeds = utils.mapDoc(doc, (part) =>
    part.type === "label" ? (embedded[part.label] ?? part.contents) : part,
  );
  return applyRange(withEmbeds, range, options);
}
