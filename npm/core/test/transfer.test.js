import assert from "node:assert/strict";
import test from "node:test";
import { decode } from "@swc-next/protocol/ast/decode";
import { encode } from "@swc-next/protocol/ast/encode";
import { createRoundtripMetadata } from "../../../packages/protocol/ast/roundtrip.js";
import { encodeGeneratorConfig } from "@swc-next/protocol/generator";
import { generateSync as generateStandalone } from "@swc-next/generator";
import * as binding from "../dist/binding.js";
import { parseSync, generateSync } from "@swc-next/core";

function assertTransfer(program, options, expected) {
  const parts = encode(program);
  const [header] = parts;
  const view = new DataView(header.buffer, header.byteOffset, header.byteLength);
  const nodes = view.getUint32(0, true);
  assert.deepEqual(parts.map(part => part.byteLength), [
    40, nodes * 8, nodes, nodes, nodes * 8, view.getUint32(4, true) * 4,
    view.getUint32(8, true) + view.getUint32(12, true),
  ]);
  const optionBits = encodeGeneratorConfig(options);
  assert.equal(binding.generateSync(...parts, optionBits), expected);
  assert.equal(generateSync(program, options).code, expected);
  assert.equal(generateStandalone(program, options).code, expected);
}

test("section transfers preserve source types, strings, and options", () => {
  const minified = { minify: true };
  const ascii = { asciiOnly: true };
  for (const lang of ["js", "ts", "jsx", "tsx", "dts"]) {
    const options = { lang, sourceType: "script" };
    const { program } = parseSync('const values = ["雪🌍", 1];', options);
    assertTransfer(program, undefined, 'const values = ["雪🌍", 1];\n');
    assertTransfer(program, minified, 'const values=["雪🌍",1];');
    assertTransfer(program, ascii, 'const values = ["\\u96EA\\u{1F30D}", 1];\n');

    program.body[0].declarations[0].init.elements[0].value = "a\uD800雪\uDC00";
    program.body[0].declarations[0].init.elements[0].raw = null;
    assertTransfer(program, ascii, 'const values = ["a\\uD800\\u96EA\\uDC00", 1];\n');
  }

  const source = "const n: number = 1;\n";
  for (const lang of ["mts", "cts"]) {
    const { program } = parseSync(source, { lang });
    const id = program.body[0].declarations[0].id;
    assert.equal(id.typeAnnotation.typeAnnotation.type, "TSNumberKeyword");
    assertTransfer(program, undefined, source);
  }
});

test("section transfers use current buffers after growth", () => {
  const { program } = parseSync("const values = [];");
  program.body[0].declarations[0].init.elements = Array.from({ length: 2000 }, (_, index) => ({
    type: "Literal", value: `${index}雪🌍\uD800`, raw: null,
  }));
  const generated = generateSync(program, { minify: true }).code;
  const roundtrip = parseSync(generated).program.body[0].declarations[0].init;
  assert.deepEqual(
    roundtrip.elements.map(element => element.value),
    program.body[0].declarations[0].init.elements.map(element => element.value),
  );
  assert.equal(generateStandalone(program, { minify: true }).code, generated);

  const empty = parseSync("");
  assertTransfer(empty.program, undefined, "");
});

test("section transfers borrow overlapping read-only views", () => {
  const parts = encode(parseSync("").program);
  const spans = parts[1];
  const extra = parts[5];
  assert.ok(spans.length > 0);
  assert.deepEqual(spans, extra.subarray(0, spans.length));

  const shared = new Uint8Array(extra);
  const inputs = parts.map(part => new Uint8Array(part));
  inputs[1] = shared.subarray(0, spans.length);
  inputs[5] = shared;
  assert.equal(binding.generateSync(...inputs, encodeGeneratorConfig()), "");
});

test("codec round-trip preserves external source offsets, parameter spans, and pure calls", () => {
  const source = "function f(a) { return /*#__PURE__*/ g(a); }";
  const sourceBytes = new TextEncoder().encode(source);
  const { program } = parseSync(source);
  const fn = program.body[0];
  const call = fn.body.body[0].argument;

  const metadata = createRoundtripMetadata({ parameterSpans: true, pureCalls: true });
  metadata.parameterSpans.set(fn.params, [10, 13]);
  metadata.pureCalls.add(call);
  const parts = encode(program, { sourceByteLength: sourceBytes.byteLength, metadata });
  const [header, spans, kinds, flags, payloads, extra, strings] = parts;
  const view = new DataView(header.buffer, header.byteOffset, header.byteLength);
  assert.equal(view.getUint32(8, true), strings.byteLength);
  assert.equal(view.getUint32(12, true), sourceBytes.byteLength);

  const payloadStart =
    (header.length + spans.length + kinds.length + flags.length + 7) & ~7;
  const buffer = new Uint8Array(
    (payloadStart + payloads.length + extra.length + strings.length + 3) & ~3,
  );
  let offset = 0;
  for (const part of [header, spans, kinds, flags]) {
    buffer.set(part, offset);
    offset += part.length;
  }
  offset = payloadStart;
  for (const part of [payloads, extra, strings]) {
    buffer.set(part, offset);
    offset += part.length;
  }

  const decodedMetadata = createRoundtripMetadata({ parameterSpans: true, pureCalls: true });
  const decoded = decode(buffer, source, { sourceBytes, metadata: decodedMetadata });
  const decodedFn = decoded.program.body[0];
  const decodedCall = decodedFn.body.body[0].argument;
  assert.deepEqual(decodedMetadata.parameterSpans.get(decodedFn.params), [10, 13]);
  assert.equal(decodedMetadata.pureCalls.has(decodedCall), true);
  assert.equal(decodedFn.id.name, "f");
  assert.equal(decodedCall.callee.name, "g");
});
