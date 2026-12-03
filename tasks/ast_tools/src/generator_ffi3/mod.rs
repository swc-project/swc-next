//! Generated lazy ESTree decoder, delta encoder, and walker tables for FFI3.

use crate::{output::RawOutput, schema::Schema};

mod estree_decoder;
mod estree_encoder;

pub(crate) fn ffi3(schema: &Schema) -> Vec<RawOutput> {
    let mut outputs = estree_decoder::estree_decoder(schema);
    outputs.extend(estree_encoder::estree_encoder(schema));
    outputs
}

pub(crate) fn visitor_keys(schema: &Schema) -> Vec<RawOutput> {
    crate::generator::estree_visitor_keys::estree_visitor_keys(schema)
        .into_iter()
        .map(|mut output| {
            output.path = output
                .path
                .replace("packages/walker/src/", "npm/core-ffi3/src-js/walker/");
            output
        })
        .collect()
}
