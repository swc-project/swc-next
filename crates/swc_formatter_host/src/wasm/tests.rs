use std::fmt::Write;

use super::{Protocol, SourceDiagnostic, WasmPlugin};
use crate::{
    DispatchOutcome, DispatchResult, EmbeddedDispatcher, EmbeddedOptions, FormatContext,
    FormatSession, InputKind, TextRequest,
};
use swc_next_formatter_core::{Doc, DocumentBufferError, LineEnding, PrintOptions, Writer};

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
const DPRINT: &str = "dprint_plugin_version_4";

fn swc(bytes: &[u8]) -> WasmPlugin {
    let format = format!(
        r#"(func (export "format") (param i32) (result i32) i32.const {})"#,
        bytes.len()
    );
    plugin(SWC, "", &format, bytes)
}

fn dprint(status: u32, bytes: &[u8]) -> WasmPlugin {
    let functions = format!(
        r#"
        (func (export "format") (param i32) (result i32) i32.const {status})
        (func (export "get_formatted_text") (result i32) i32.const {0})
        (func (export "get_error_text") (result i32) i32.const {0})"#,
        bytes.len()
    );
    plugin(DPRINT, "", &functions, bytes)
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

    let plugin = dprint(1, b"left right  \r\n  next\r");
    assert_eq!(plugin.protocol(), Protocol::DprintV4);
    let doc = session.produce(&plugin, "input", "file.test").unwrap();
    assert!(doc.will_break());
    assert_eq!(print(&session, &doc, 9), "left right  \n  next\n");
    let copy = doc.encode();
    let options = PrintOptions {
        line_ending: LineEnding::CrLf,
        ..session.print_options()
    };
    assert_eq!(
        session.decode(&copy).unwrap().print(options),
        "left right  \r\n  next\r\n"
    );
}

#[test]
fn dprint_results() {
    let session = FormatSession::default();
    let doc = session.produce(&dprint(0, b""), "λ\n", "a.txt").unwrap();
    assert_eq!(doc.print(session.print_options()), "λ\n");

    let doc = session.produce(&dprint(1, b""), "delete", "a.txt").unwrap();
    assert!(doc.is_empty());

    let error = session
        .produce(&dprint(2, b"failed"), "input", "a.txt")
        .err()
        .unwrap();
    assert_eq!(error.to_string(), "failed");

    assert!(session.produce(&dprint(3, b""), "input", "a.txt").is_err());
    assert!(
        session
            .produce(&dprint(1, &[0xff]), "input", "a.txt")
            .is_err()
    );
}

#[test]
fn syntax_overrides() {
    let plugin = dprint(0, b"");
    let layout = br#"{"lineWidth":120,"indentWidth":4,"useTabs":true,"newLineKind":"crlf"}"#;
    let plugin = plugin.with_overrides(layout.to_vec()).unwrap();
    let session = FormatSession::default();
    let doc = session.produce(&plugin, "input", "a.txt").unwrap();
    assert_eq!(doc.print(session.print_options()), "input");

    let mixed = br#"{"lineWidth":120,"preferSingleLine":false}"#;
    let plugin = plugin.with_overrides(mixed.to_vec()).unwrap();
    assert_eq!(plugin.overrides, br#"{"preferSingleLine":false}"#);
    assert!(plugin.with_overrides(b"[]".to_vec()).is_err());

    let plugin = group().with_overrides(vec![0xff]).unwrap();
    assert_eq!(plugin.overrides, [0xff]);
}

#[test]
fn dprint_exceptions() {
    // NativeAOT plugins can catch an exception by reference inside the guest.
    let plugin = plugin(
        DPRINT,
        "",
        r#"(tag $status (param i32))
           (func (export "format") (param i32) (result i32)
             (block $caught (result i32 exnref)
               (try_table (catch_ref $status $caught)
                 (throw $status (i32.const 1)))
               unreachable)
             drop)
           (func (export "get_formatted_text") (result i32) i32.const 2)"#,
        b"ok",
    );
    let session = FormatSession::default();
    let doc = session.produce(&plugin, "input", "a.txt").unwrap();
    assert_eq!(doc.print(session.print_options()), "ok");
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

    // The instance already has one page. Growing by 128 MiB must fail.
    let limited = plugin(
        DPRINT,
        "",
        r#"(func (export "format") (param i32) (result i32)
             (if (i32.ne (memory.grow (i32.const 2048)) (i32.const -1))
               (then unreachable))
             i32.const 0)"#,
        &[],
    );
    let doc = session.produce(&limited, "input", "a.txt").unwrap();
    assert_eq!(doc.print(session.print_options()), "input");
}

#[test]
fn protocol_detection() {
    let unknown = wat::parse_str(
        r#"(module (func (export "dprint_plugin_version_5") (result i32) i32.const 5))"#,
    )
    .unwrap();
    assert!(WasmPlugin::new(&unknown).is_err());

    let both = wat::parse_str(
        r#"(module
        (func (export "swc_formatter_plugin_version_1") (result i32) i32.const 1)
        (func (export "dprint_plugin_version_4") (result i32) i32.const 4))"#,
    )
    .unwrap();
    assert!(WasmPlugin::new(&both).is_err());
}

fn swc_info(bytes: &[u8]) -> WasmPlugin {
    let functions = format!(
        r#"(func (export "get_plugin_info") (result i32) i32.const {})"#,
        bytes.len()
    );
    plugin(SWC, "", &functions, bytes)
}

#[test]
fn discovery() {
    let words = swc_info(br#"{"name":"words","fileExtensions":["txt","words"]}"#);
    let info = words.info().unwrap();
    assert_eq!(info.name, "words");
    assert_eq!(info.file_extensions, ["txt", "words"]);
    assert!(info.file_names.is_empty());

    let name = br#"{"name":"json"}"#;
    let matching = br#"{"fileExtensions":["json"],"fileNames":[".config"]}"#;
    let functions = format!(
        r#"(func (export "get_plugin_info") (result i32) i32.const {offset})
           (func (export "get_config_file_matching") (param i32) (result i32)
             (memory.copy (i32.const 0) (i32.const {offset}) (i32.const {len}))
             i32.const {len})"#,
        offset = name.len(),
        len = matching.len(),
    );
    let bytes = [name.as_slice(), matching.as_slice()].concat();
    let info = plugin(DPRINT, "", &functions, &bytes).info().unwrap();
    assert_eq!(info.name, "json");
    assert_eq!(info.file_extensions, ["json"]);
    assert_eq!(info.file_names, [".config"]);

    let invalid = swc_info(br#"{"name":"words","fileExtensions":[1]}"#);
    assert!(invalid.info().is_err());
    assert!(group().info().is_err());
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

    let result = embed(&session, dprint(2, b"invalid input"));
    assert!(matches!(result, DispatchOutcome::Fallback(_)));

    let result = embed(&session, group().with_fuel(0));
    assert!(matches!(result, DispatchOutcome::Fallback(_)));

    let result = embed(&session, dprint(1, b""));
    assert!(matches!(result, DispatchOutcome::Formatted(doc) if doc.is_empty()));
}

#[test]
fn embedded_dispatch() {
    let session = FormatSession::default();
    let route = Route(group());
    let context = session.context_with_dispatcher(&route, EmbeddedOptions::default());
    let parent = plugin(
        DPRINT,
        r#"(import "dprint" "host_format" (func $format (param i32 i32 i32 i32 i32 i32 i32 i32) (result i32)))
           (import "dprint" "host_get_formatted_text" (func $len (result i32)))
           (import "dprint" "host_write_buffer" (func $write (param i32)))"#,
        r#"(data (i32.const 100) "file.test")
           (data (i32.const 200) "{\22lineWidth\22:9}")
           (func (export "format") (param i32) (result i32)
             (call $format (i32.const 100) (i32.const 9) (i32.const 0) (i32.const 4)
               (i32.const 200) (i32.const 15) (i32.const 4096) (i32.const 4)))
           (func (export "get_formatted_text") (result i32)
             call $len (call $write (i32.const 0)))"#,
        &[],
    );
    let doc = context.produce(&parent, "body", "a.md").unwrap();
    assert_eq!(doc.print(context.print_options()), "left\nright");

    let doc = session.produce(&parent, "body", "a.md").unwrap();
    assert_eq!(doc.print(session.print_options()), "body");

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
