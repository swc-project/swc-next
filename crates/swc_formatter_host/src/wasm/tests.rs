use std::fmt::Write;

use super::{Protocol, SourceDiagnostic, WasmPlugin};
use crate::{
    DispatchOutcome, DispatchResult, EmbeddedDispatcher, EmbeddedOptions, FormatContext,
    FormatSession, InputKind, TextRequest,
};
use swc_next_formatter_core::{Doc, DocumentBufferError, PrintOptions, Writer};

// Keep the input region separate from a response prepared by the test. Guests
// can also write a host callback's result into the response region at zero.
fn plugin(marker: &str, imports: &str, functions: &str, response: &[u8]) -> WasmPlugin {
    let mut data = String::new();
    for byte in response {
        write!(data, "\\{byte:02x}").unwrap();
    }
    let module = format!(
        r#"(module
        {imports}
        (memory (export "memory") 1)
        (data (i32.const 0) "{data}")
        (func (export "{marker}") (result i32) unreachable)
        (func (export "clear_shared_bytes") (param i32) (result i32) i32.const 4096)
        (func (export "get_shared_bytes_ptr") (result i32) i32.const 0)
        (func (export "register_config") (param i32))
        (func (export "set_file_path"))
        {functions})"#
    );
    WasmPlugin::new(&wat::parse_str(module).unwrap()).unwrap()
}

const SWC: &str = "swc_formatter_plugin_version_1";

fn swc(bytes: &[u8]) -> WasmPlugin {
    let format = format!(
        r#"(func (export "format") (param i32) (result i32) i32.const {})"#,
        bytes.len()
    );
    plugin(SWC, "", &format, bytes)
}

fn group() -> WasmPlugin {
    let session = FormatSession::default();
    let mut writer = Writer::new(session.allocator());
    writer.group(false, |writer| {
        writer.text("left");
        writer.line();
        writer.text("right");
    });
    swc(&writer.finish().encode())
}

fn print(session: &FormatSession, doc: &Doc<'_>, width: u16) -> String {
    let mut writer = Writer::new(session.allocator());
    writer.write_doc(doc);
    writer.finish().print(PrintOptions {
        line_width: width,
        ..session.print_options()
    })
}

#[test]
fn document_layout() {
    let session = FormatSession::default();
    let plugin = group();
    assert_eq!(plugin.protocol(), Protocol::SwcV1);
    let doc = session.produce(&plugin, "input", "file.test").unwrap();
    drop(plugin);
    assert_eq!(print(&session, &doc, 10), "left right");
    assert_eq!(print(&session, &doc, 9), "left\nright");
}

#[test]
fn document_validation() {
    let session = FormatSession::default();
    let diagnostic = swc(b"SWCE\0\0\0\0\0\0\0\0\x02\0\0\0invalid");
    let error = session.produce(&diagnostic, "λ", "a.txt").err().unwrap();
    assert_eq!(
        error.downcast_ref::<SourceDiagnostic>().unwrap().range,
        0..2
    );

    let error = session.produce(&diagnostic, "a", "a.txt").err().unwrap();
    assert!(!error.is::<SourceDiagnostic>());

    let error = session.produce(&swc(b"SWCD"), "", "a.txt").err().unwrap();
    assert!(error.is::<DocumentBufferError>());

    let oversized = plugin(
        SWC,
        "",
        r#"(func (export "format") (param i32) (result i32) i32.const -1)"#,
        &[],
    );
    assert!(session.produce(&oversized, "", "a.txt").is_err());
}

#[test]
fn instance_limits() {
    let session = FormatSession::default();
    let limited = group().with_fuel(0);
    assert!(session.produce(&limited, "", "a.txt").is_err());
}

struct Route(WasmPlugin);

impl EmbeddedDispatcher for Route {
    fn dispatch_text<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TextRequest<'a, '_>,
    ) -> DispatchResult<Doc<'a>> {
        assert_eq!(context.depth(), 1);
        assert_eq!(request.language, "test");
        assert_eq!(request.source, "body");
        Ok(self
            .0
            .produce_embedded(context, request.source, "file.test"))
    }
}

fn embed(session: &FormatSession, plugin: WasmPlugin) -> DispatchOutcome<Doc<'_>> {
    session
        .context_with_dispatcher(&Route(plugin), EmbeddedOptions::default())
        .embed_text("test", InputKind::Document, "body")
        .unwrap()
}

#[test]
fn embedded_fallback() {
    let session = FormatSession::default();
    let diagnostic = SourceDiagnostic::new(0..4, "invalid input").encode();
    let result = embed(&session, swc(&diagnostic));
    assert!(matches!(result, DispatchOutcome::Fallback(_)));

    let result = embed(&session, group().with_fuel(0));
    assert!(matches!(result, DispatchOutcome::Fallback(_)));
}

#[test]
fn embedded_dispatch() {
    let session = FormatSession::default();
    let route = Route(group());
    let context = session.context_with_dispatcher(&route, EmbeddedOptions::default());
    let parent = plugin(
        SWC,
        r#"(import "swc" "host_format" (func $format (param i32 i32 i32 i32) (result i32)))
           (import "swc" "host_write_buffer" (func $write (param i32)))"#,
        // Both siblings must be dispatched at depth one after re-entering Wasm.
        r#"(data (i32.const 100) "test")
           (func $child (result i32)
             (call $format (i32.const 100) (i32.const 4) (i32.const 4096) (i32.const 4)))
           (func (export "format") (param i32) (result i32)
             (drop (call $child))
             (call $child)
             (call $write (i32.const 0)))"#,
        &[],
    );
    let doc = context.produce(&parent, "body", "a.md").unwrap();
    assert_eq!(print(&session, &doc, 10), "left right");
    assert_eq!(print(&session, &doc, 9), "left\nright");

    let limited = EmbeddedOptions {
        max_depth: 0,
        ..Default::default()
    };
    let context = session.context_with_dispatcher(&route, limited);
    assert!(context.produce(&parent, "body", "a.md").is_err());
}
