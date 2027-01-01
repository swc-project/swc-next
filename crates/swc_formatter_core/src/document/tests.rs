use swc_next_allocator::Allocator;

use super::{ConditionTarget, Doc, Fragment, GroupRequest, Instruction, LabelId, Writer};
use crate::{IndentIfBreakOptions, IndentStyle, LineEnding, PrintOptions};

fn write_comment_suffix<'a>(writer: &mut Writer<'a>, text: &'a str) {
    writer.space();
    writer.text(text);
    writer.break_parent();
}

fn nested_document(options: PrintOptions) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("{");
    writer.indent(|writer| {
        writer.hard_line();
        writer.text("{");
        writer.indent(|writer| {
            writer.hard_line();
            writer.text("value;");
        });
        writer.hard_line();
        writer.text("}");
    });
    writer.hard_line();
    writer.text("}");
    writer.hard_line();
    writer.finish().print(options)
}

fn line_document(options: PrintOptions) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("first");
    writer.hard_line();
    writer.text("second");
    writer.hard_line();
    writer.finish().print(options)
}

fn resumed_scope_document(request: GroupRequest, options: PrintOptions) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let id = writer.next_group_id();
    let outer = writer.begin_group(GroupRequest::Auto, Some(id));
    writer.text("A(");
    let indent = writer.begin_indent();
    writer.soft_line();
    let inner = writer.begin_group(request, None);
    writer.text("x");
    writer.line();
    writer.text("y");
    writer.end_group(inner);
    writer.end_indent(indent);
    writer.soft_line();
    writer.text(")");
    writer.end_group(outer);
    writer.if_break_for(ConditionTarget::Group(id), "!");
    writer.finish().print(options)
}

#[test]
fn resumed_scopes() {
    let options = PrintOptions::default();
    let flat = resumed_scope_document(GroupRequest::Auto, options);
    assert_eq!(flat, "A(x y)");

    let narrow = PrintOptions {
        line_width: 4,
        ..options
    };
    let broken = resumed_scope_document(GroupRequest::Auto, narrow);
    assert_eq!(broken, "A(\n  x\n  y\n)!");

    let expanded = resumed_scope_document(GroupRequest::Expanded, options);
    assert_eq!(expanded, "A(\n  x\n  y\n)!");
}

#[test]
fn group_line_observations() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let group = writer.begin_group(GroupRequest::Auto, None);
    writer.hard_line_without_break_parent();
    let (_, observed) = writer
        .write_with_intrinsic_lines(|w| {
            w.end_group(group);
            Ok::<_, ()>(())
        })
        .unwrap();
    assert!(!observed);

    writer.label(LabelId(0), |w| w.text("tail"));
    let source = writer.finish();
    let mut writer = Writer::new(&allocator);
    let root = writer.import_doc(&source);
    assert!(writer.resolve_labels(root, &[]).has_intrinsic_lines());

    let (group, observed) = writer
        .write_with_intrinsic_lines(|w| {
            w.hard_line();
            Ok::<_, ()>(w.begin_group(GroupRequest::Auto, None))
        })
        .unwrap();
    assert!(observed);
    writer.end_group(group);

    let id = writer.next_group_id();
    let group = writer.begin_group(GroupRequest::Auto, Some(id));
    let indent = writer.begin_indent();
    let observed = writer
        .write_with_line_breaks(|w| {
            w.line();
            w.end_indent(indent);
            w.end_group(group);
            Ok::<_, ()>(())
        })
        .unwrap();
    assert!(observed);
}

fn rollback_document(allocator: &Allocator) -> (Doc<'_>, Result<(), &'static str>, bool) {
    let mut writer = Writer::new(allocator);
    let discard = |w: &mut Writer<'_>| {
        let _indent = w.begin_indent();
        w.named_group(true, |w| w.hard_line());
        Err("discard")
    };

    let group = writer.begin_group(GroupRequest::Auto, None);
    writer.text("left");
    writer.line();
    let (result, observed) = writer
        .write_with_intrinsic_lines(|w| Ok::<_, ()>(w.try_write(discard)))
        .unwrap();
    writer.text("right");
    writer.end_group(group);
    (writer.finish(), result, observed)
}

fn nested_write_document(allocator: &Allocator) -> (Doc<'_>, i32, Result<(), ()>) {
    let mut writer = Writer::new(allocator);
    let (value, nested) = writer
        .try_write(|w| {
            w.text("before");
            let nested = w.try_write(|w| {
                w.text("discard");
                Err(())
            });
            w.hard_line();
            w.text("after");
            Ok::<_, ()>((42, nested))
        })
        .unwrap();
    (writer.finish(), value, nested)
}

#[test]
fn speculative_writes() {
    let allocator = Allocator::new();
    let options = PrintOptions::default();
    let (doc, result, observed) = rollback_document(&allocator);
    assert_eq!(result, Err("discard"));
    assert!(!observed);
    assert_eq!(doc.group_count, 0);
    assert!(matches!(
        doc.root.elements()[0],
        Instruction::StartGroupWithFlatWidth { .. }
    ));
    assert_eq!(doc.print(options), "left right");

    let (doc, value, nested) = nested_write_document(&allocator);
    assert_eq!(value, 42);
    assert!(nested.is_err());
    assert_eq!(doc.print(options), "before\nafter");
}

#[test]
fn speculative_sequences() {
    let allocator = Allocator::new();
    // Check capacity before writing, midway through the sequence, or never.
    for reserve in [0, 4, 16] {
        let mut writer = Writer::new(&allocator);
        writer.reserve_instructions(reserve);
        let start = |w: &mut Writer<'_>| w.text("values");
        let item = |w: &mut Writer<'_>, n| {
            w.space();
            w.text(if n { "yes" } else { "no" });
        };

        assert!(!writer.try_write_sequence(std::iter::empty(), 2, start, item));

        let invalid = [Some(true), Some(false), None];
        assert!(!writer.try_write_sequence(invalid.into_iter(), 2, start, item));

        let valid = [Some(false), Some(true)];
        assert!(writer.try_write_sequence(valid.into_iter(), 2, start, item));
        assert_eq!(
            writer.finish().print(PrintOptions::default()),
            "values no yes"
        );
    }
}

fn line_request_document<'a>(
    allocator: &'a Allocator,
    line: impl FnOnce(&mut Writer<'a>),
) -> Doc<'a> {
    let mut writer = Writer::new(allocator);
    writer.group(false, |writer| {
        writer.text("a");
        line(writer);
        writer.text("b");
        writer.line();
        writer.text("c");
        writer.if_break("B");
        writer.if_flat("F");
    });
    writer.finish()
}

fn indented_line_doc<'a>(allocator: &'a Allocator, line: impl FnOnce(&mut Writer<'a>)) -> Doc<'a> {
    let mut writer = Writer::new(allocator);
    writer.group(false, |writer| {
        writer.indent(|writer| {
            writer.text("a ");
            line(writer);
            writer.text("b");
        });
        writer.if_break("B");
        writer.if_flat("F");
    });
    writer.finish()
}

fn text_layout_document<'a>(
    allocator: &'a Allocator,
    text: impl FnOnce(&mut Writer<'a>),
) -> Doc<'a> {
    let mut writer = Writer::new(allocator);
    writer.group(false, |writer| {
        text(writer);
        writer.line();
        writer.text("c");
        writer.if_break("B");
        writer.if_flat("F");
    });
    writer.finish()
}

fn indented_text_document<'a>(allocator: &'a Allocator, text: &'a str) -> Doc<'a> {
    let mut writer = Writer::new(allocator);
    writer.indent(|writer| {
        writer.hard_line();
        writer.text(text);
        writer.text("end");
    });
    writer.finish()
}

fn independent_document(allocator: &Allocator) -> Doc<'_> {
    let mut writer = Writer::new(allocator);
    let group = writer.named_group(false, |writer| {
        writer.text("first");
        writer.line();
        writer.text("second");
    });
    writer.indent_if_break(group, |writer| {
        writer.hard_line();
        writer.text("last");
    });
    writer.finish()
}

#[test]
fn compact_borrows() {
    use super::thin::{ThinSlice, ThinStr};

    let values = [String::from("first"), String::from("second")];
    let borrowed = ThinSlice::new(&values);
    let copied = borrowed;
    assert_eq!(borrowed.get(), values);
    assert_eq!(copied.get().as_ptr(), values.as_ptr());

    let empty: &[u64] = &[];
    let borrowed = ThinSlice::new(empty);
    assert_eq!(borrowed.get(), empty);
    assert_eq!(borrowed.get().as_ptr(), empty.as_ptr());

    let source = String::from("世界👩\u{200d}💻");
    let text = ThinStr::new(&source);
    assert_eq!(text.as_str(), source);
    assert_eq!(text.as_str().as_ptr(), source.as_ptr());

    // Packed instruction payloads can place the stored pointer off its natural
    // alignment. Reconstructing the borrow must copy it before dereferencing.
    #[repr(C, packed)]
    struct Packed<'a> {
        prefix: u8,
        values: ThinSlice<'a, u64>,
        text: ThinStr<'a>,
    }
    let values = [1, 2, 3];
    let packed = Packed {
        prefix: 0,
        values: ThinSlice::new(&values),
        text,
    };
    let borrowed = packed.values;
    let text = packed.text;
    assert_eq!(borrowed.get(), values);
    assert_eq!(text.as_str(), source);
}

#[test]
fn compact_scopes() {
    let allocator = Allocator::new();
    let source = String::from("世界");
    let mut writer = Writer::new(&allocator);
    let fragment = record(&mut writer, |writer| writer.text(source.as_str()));
    let flat = fragment.try_flat().unwrap();
    writer.write_fragment(fragment);
    writer.line_suffix(|writer| {
        writer.text_copied(" // generated");
        writer.break_parent();
    });
    writer.hard_line();
    writer.write_flat_fragment(flat);
    let doc = writer.finish();
    // Later arena allocations must preserve the sealed instructions and text.
    let _later = allocator.alloc_str(&"later".repeat(1024));
    assert_eq!(
        doc.print(PrintOptions::default()),
        "世界 // generated\n世界"
    );
}

#[test]
fn compact_widths() {
    use super::text::Text;

    let ascii = "a".repeat(80_000);
    let text = Text::new(&ascii);
    assert_eq!(text.clean_ascii_width(), Some(80_000));
    assert_eq!(text.advance_column(17), 80_017);

    let unicode = "界".repeat(40_000);
    let text = Text::new(&unicode);
    assert_eq!(text.clean_width(), Some(usize::from(u16::MAX)));
    assert_eq!(text.advance_column(17), usize::from(u16::MAX) + 17);

    let controls = "界\tend";
    let text = Text::new(controls);
    assert_eq!(text.clean_width(), Some(6));
    assert_eq!(text.advance_column(17), 23);
}

#[cfg(target_pointer_width = "64")]
#[test]
fn compact_bounds() {
    let too_long = [(); u32::MAX as usize + 1];
    assert!(std::panic::catch_unwind(|| super::thin::ThinSlice::new(&too_long)).is_err());
}

#[test]
fn independent_documents() {
    let allocator = Allocator::new();
    let narrow = independent_document(&allocator);
    let wide = independent_document(&allocator);
    let options = PrintOptions {
        line_width: 8,
        indent_style: IndentStyle::Tab,
        line_ending: LineEnding::CrLf,
        ..PrintOptions::default()
    };

    assert_eq!(narrow.print(options), "first\r\nsecond\r\n\tlast");
    assert_eq!(wide.print(PrintOptions::default()), "first second\nlast");
}

fn aligned_document(options: PrintOptions) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.text("prefix");
        writer.indent(|writer| {
            writer.line();
            writer.if_flat("(");
            writer.align(2, |writer| {
                writer.text("first");
                writer.indent(|writer| {
                    writer.line();
                    writer.text("second");
                });
            });
            writer.if_flat(")");
        });
    });
    writer.finish().print(options)
}

#[test]
fn aligned_groups() {
    assert_eq!(
        aligned_document(PrintOptions::default()),
        "prefix (first second)"
    );

    let narrow = PrintOptions {
        line_width: 8,
        ..PrintOptions::default()
    };
    assert_eq!(aligned_document(narrow), "prefix\n  first\n      second");

    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        ..narrow
    };
    assert_eq!(aligned_document(tabs), "prefix\n\tfirst\n\t\t\tsecond");
}

fn absolute_document(width: usize, options: PrintOptions) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("{");
    writer.indent(|writer| {
        writer.align(3, |writer| {
            writer.hard_line();
            writer.text("before");
            writer.absolute_indent(width, |writer| {
                writer.hard_line();
                writer.text("root");
                writer.indent(|writer| {
                    writer.hard_line();
                    writer.text("child");
                });
            });
            writer.hard_line();
            writer.text("after");
        });
    });
    writer.hard_line();
    writer.text("}");
    writer.finish().print(options)
}

#[test]
fn absolute_indentation() {
    let spaces = PrintOptions::default();
    assert_eq!(
        absolute_document(0, spaces),
        "{\n     before\nroot\n  child\n     after\n}"
    );

    assert_eq!(
        absolute_document(3, spaces),
        "{\n     before\n   root\n     child\n     after\n}"
    );

    assert_eq!(
        absolute_document(6, spaces),
        "{\n     before\n      root\n        child\n     after\n}"
    );

    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        ..spaces
    };
    assert_eq!(
        absolute_document(3, tabs),
        "{\n\t   before\n\t\troot\n\t\t\tchild\n\t   after\n}"
    );

    assert_eq!(
        absolute_document(1, tabs),
        "{\n\t   before\n root\n\t\tchild\n\t   after\n}"
    );

    let zero = PrintOptions {
        indent_width: 0.try_into().unwrap(),
        ..spaces
    };
    assert_eq!(
        absolute_document(3, zero),
        "{\n   before\n   root\n   child\n   after\n}"
    );
}

fn absolute_fragment_document(flat: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let fragment = record(&mut writer, |writer| {
        writer.absolute_indent(3, |writer| {
            writer.text("left");
            writer.line();
            writer.text("right");
        });
    });
    writer.text("{");
    writer.indent(|writer| {
        writer.hard_line();
        if flat {
            writer.write_flat_fragment(fragment.try_flat().unwrap());
        } else {
            writer.write_fragment(fragment);
        }
        writer.hard_line();
        writer.text("after");
    });
    writer.hard_line();
    writer.text("}");
    writer.finish().print(PrintOptions::default())
}

#[test]
fn absolute_fragment_views() {
    assert_eq!(
        absolute_fragment_document(false),
        "{\n  left\n   right\n  after\n}"
    );

    assert_eq!(
        absolute_fragment_document(true),
        "{\n  left right\n  after\n}"
    );
}

fn write_pair<'a>(writer: &mut Writer<'a>, first: &'a str, last: &'a str) {
    writer.group(false, |writer| {
        writer.text("[");
        writer.indent(|writer| {
            writer.soft_line();
            writer.text(first);
            writer.text(",");
            writer.line();
            writer.text(last);
            writer.if_break(",");
        });
        writer.soft_line();
        writer.text("]");
    });
}

fn pair_document(first: &str, last: &str, width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    write_pair(&mut writer, first, last);
    writer.text(";");
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn nested_group_document(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(true, |writer| {
        writer.text("[");
        writer.indent(|writer| {
            writer.soft_line();
            write_pair(writer, "aa", "bb");
            writer.text(",");
            writer.line();
            writer.text("tail");
            writer.if_break(",");
        });
        writer.soft_line();
        writer.text("]");
    });
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn flat_width_document(width: u16, write: impl FnOnce(&mut Writer<'_>)) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    write(&mut writer);
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn flat_width_layout(width: u16) -> String {
    flat_width_document(width, |writer| {
        writer.group(false, |writer| {
            writer.text("return");
            writer.space();
            writer.group(false, |writer| {
                writer.if_break("(");
                writer.indent(|writer| {
                    writer.soft_line();
                    writer.group(false, |writer| {
                        writer.text("first");
                        writer.line();
                        writer.text("second");
                    });
                });
                writer.soft_line();
                writer.if_break(")");
            });
            writer.text(";");
        });
    })
}

#[test]
fn prepared_group_layouts() {
    assert_eq!(flat_width_layout(20), "return first second;");

    assert_eq!(flat_width_layout(19), "return (\n  first second\n);");

    assert_eq!(flat_width_layout(14), "return (\n  first second\n);");

    assert_eq!(flat_width_layout(13), "return (\n  first\n  second\n);");
}

fn prepared_boundary(
    width: u16,
    before: &'static str,
    after: &'static str,
    write: impl FnOnce(&mut Writer<'_>),
) -> String {
    flat_width_document(width, |writer| {
        writer.text(before);
        writer.group(false, write);
        writer.text(after);
    })
}

fn write_prepared_lines(writer: &mut Writer<'_>) {
    writer.line();
    writer.text("b");
    writer.line();
}

fn write_empty_prepared_lines(writer: &mut Writer<'_>) {
    writer.line();
    writer.line();
}

fn prepared_empty_continuation(width: u16) -> String {
    flat_width_document(width, |writer| {
        writer.group(false, |writer| {
            writer.text("a");
            writer.line();
            writer.group(false, |_| {});
            writer.text("b");
        });
    })
}

fn prepared_nested_continuation(width: u16) -> String {
    flat_width_document(width, |writer| {
        writer.group(false, |writer| {
            writer.text("a");
            writer.line();
            writer.group(false, |writer| {
                writer.text("b");
                writer.line();
                writer.text("c");
            });
        });
        writer.text(" d");
    })
}

fn nested_group_boundaries(width: u16, prefix: &str) -> String {
    flat_width_document(width, |writer| {
        writer.group(false, |writer| {
            writer.text_copied(prefix);
            writer.group(false, |writer| {
                writer.line();
                writer.text("b");
                writer.line();
            });
            writer.text("c");
        });
        writer.text("d");
    })
}

#[test]
fn prepared_group_continuations() {
    assert_eq!(
        prepared_boundary(5, "a", "c", write_prepared_lines),
        "a b c"
    );

    assert_eq!(
        prepared_boundary(4, "a", "c", write_prepared_lines),
        "a\nb\nc"
    );

    assert_eq!(
        prepared_boundary(3, "a", "c", write_empty_prepared_lines),
        "a  c"
    );

    assert_eq!(
        prepared_boundary(1, "a", "", write_empty_prepared_lines),
        "a  "
    );

    assert_eq!(prepared_empty_continuation(2), "a\nb");

    assert_eq!(prepared_nested_continuation(6), "a\nb c d");

    assert_eq!(prepared_nested_continuation(4), "a\nb\nc d");

    assert_eq!(nested_group_boundaries(6, "a"), "a b cd");

    assert_eq!(nested_group_boundaries(5, "a"), "a\nb\ncd");
}

#[test]
fn prepared_group_spaces() {
    let spaces = flat_width_document(5, |writer| {
        writer.text("a");
        writer.space();
        writer.group(false, |writer| {
            writer.space();
            writer.if_break("(");
            writer.text("b");
            writer.space();
            writer.space();
            writer.text("c");
            writer.space();
            writer.if_break(")");
        });
        writer.hard_line();
        writer.text("d");
    });
    assert_eq!(spaces, "a  (b  c )\nd");

    let empty_leading = flat_width_document(4, |writer| {
        writer.text("a");
        writer.text(" ");
        writer.group(false, |writer| {
            writer.if_flat("");
            writer.space();
            writer.if_break("(");
            writer.text("b");
            writer.if_break(")");
        });
        writer.hard_line();
        writer.text("c");
    });
    assert_eq!(empty_leading, "a  b\nc");

    let empty_middle = flat_width_document(4, |writer| {
        writer.group(false, |writer| {
            writer.if_break("(");
            writer.text("a");
            writer.space();
            writer.if_flat("");
            writer.space();
            writer.text("b");
            writer.if_break(")");
        });
    });
    assert_eq!(empty_middle, "a  b");

    let empty_trailing = flat_width_document(3, |writer| {
        writer.text("a");
        writer.space();
        writer.group(false, |writer| {
            writer.if_break("(");
            writer.text("b");
            writer.space();
            writer.if_flat("");
            writer.if_break(")");
        });
        writer.hard_line();
        writer.text("c");
    });
    assert_eq!(empty_trailing, "a (b )\nc");
}

fn flat_width_text(text: &str, width: u16) -> String {
    flat_width_document(width, |writer| {
        writer.text("a");
        writer.space();
        writer.group(false, |writer| {
            writer.if_break("(");
            writer.indent(|writer| {
                writer.soft_line();
                writer.text_copied(text);
            });
            writer.soft_line();
            writer.if_break(")");
        });
        writer.text(";");
    })
}

#[test]
fn prepared_group_columns() {
    assert_eq!(flat_width_text("世界", 7), "a 世界;");

    assert_eq!(flat_width_text("世界", 6), "a (\n  世界\n);");

    assert_eq!(flat_width_text("a\tb", 6), "a a\tb;");

    assert_eq!(flat_width_text("a\tb", 5), "a (\n  a\tb\n);");

    assert_eq!(flat_width_text("a\u{7f}b", 6), "a a\u{7f}b;");

    assert_eq!(flat_width_text("a\u{7f}b", 5), "a (\n  a\u{7f}b\n);");
}

#[test]
fn prepared_group_fallbacks() {
    let hard_line = flat_width_document(2, |writer| {
        writer.group(false, |writer| {
            writer.text("a");
            writer.hard_line();
            writer.text("long");
        });
    });
    assert_eq!(hard_line, "a\nlong");

    let named = flat_width_document(3, |writer| {
        writer.group(false, |writer| {
            let group = writer.named_group(false, |writer| {
                writer.text("aa");
                writer.line();
                writer.text("bb");
            });
            writer.indent_if_break(group, |writer| {
                writer.soft_line_if_break(group);
                writer.text("c");
            });
        });
    });
    assert_eq!(named, "aa\nbb\n  c");

    let prefix = "a".repeat(usize::from(u16::MAX) - 3);
    let overlong = nested_group_boundaries(u16::MAX, &prefix);
    assert_eq!(overlong.strip_prefix(prefix.as_str()), Some("\nb\ncd"));
}

#[test]
fn prepared_group_flat_views() {
    let flat = flat_width_document(4, |writer| {
        let fragment = record(writer, |writer| {
            writer.group(false, |writer| {
                writer.if_break("(");
                writer.text("first");
                writer.line();
                writer.if_flat("second");
                writer.if_break(")");
            });
        });
        writer.text("prefix ");
        writer.write_flat_fragment(fragment.try_flat().unwrap());
    });
    assert_eq!(flat, "prefix first second");
}

fn probe_line_continuation(hard: bool) -> String {
    flat_width_document(3, |writer| {
        writer.group(false, |writer| {
            writer.text("a");
            writer.line();
            writer.text("b");
        });
        writer.text("xx");
        if hard {
            writer.hard_line();
        } else {
            writer.soft_line();
        }
        writer.text("c");
    })
}

#[test]
fn probe_overflow_boundaries() {
    assert_eq!(probe_line_continuation(true), "a\nbxx\nc");

    assert_eq!(probe_line_continuation(false), "a\nbxx\nc");

    let conditional = flat_width_document(3, |writer| {
        let group = writer.named_group(false, |writer| {
            writer.text("a");
            writer.line();
            writer.text("b");
        });
        writer.soft_line_if_break(group);
        writer.text("cc");
    });
    assert_eq!(conditional, "a\nb\ncc");
}

fn probe_space_continuation(literal: bool) -> String {
    flat_width_document(3, |writer| {
        writer.group(false, |writer| {
            writer.text("a");
            writer.line();
            writer.text("b");
        });
        if literal {
            writer.text(" ");
        } else {
            writer.space();
        }
        writer.hard_line();
        writer.text("c");
    })
}

#[test]
fn probe_space_continuations() {
    assert_eq!(probe_space_continuation(false), "a\nb\nc");

    assert_eq!(probe_space_continuation(true), "a\nb\nc");
}

fn dependent_document(options: PrintOptions) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.text("target =");
        let separator = writer.named_group(false, |writer| {
            writer.indent(Writer::line);
        });
        writer.indent_if_break(separator, |writer| write_pair(writer, "first", "second"));
    });
    writer.text(";");
    writer.finish().print(options)
}

fn conditional_indentation_document(named: bool, expanded: bool, negate: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let mut options = IndentIfBreakOptions {
        negate,
        ..IndentIfBreakOptions::default()
    };
    if named {
        let group = writer.named_group(expanded, |w| w.text("g"));
        options.target = ConditionTarget::Group(group);
        writer.indent_if_break_with_options(options, |w| {
            w.hard_line();
            w.text("x");
        });
    } else {
        writer.group(expanded, |w| {
            write_conditional_line(w, options);
        });
    }
    let doc = writer.finish();
    assert_decoded_prints(Doc { ..doc }, PrintOptions::default());
    doc.print(PrintOptions::default())
}

fn write_conditional_line(writer: &mut Writer<'_>, options: IndentIfBreakOptions) {
    writer.indent_if_break_with_options(options, |w| {
        w.hard_line_without_break_parent();
        w.text("x");
    });
}

#[test]
fn conditional_indentation_options() {
    assert_eq!(conditional_indentation_document(true, false, false), "g\nx");
    assert_eq!(
        conditional_indentation_document(true, false, true),
        "g\n  x"
    );
    assert_eq!(
        conditional_indentation_document(true, true, false),
        "g\n  x"
    );
    assert_eq!(conditional_indentation_document(true, true, true), "g\nx");
    assert_eq!(conditional_indentation_document(false, false, false), "\nx");
    assert_eq!(
        conditional_indentation_document(false, false, true),
        "\n  x"
    );
    assert_eq!(
        conditional_indentation_document(false, true, false),
        "\n  x"
    );
    assert_eq!(conditional_indentation_document(false, true, true), "\nx");

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let group = writer.next_group_id();
    let options = IndentIfBreakOptions {
        target: ConditionTarget::Group(group),
        negate: true,
    };
    writer.indent_if_break_with_options(options, |w| w.text("hidden"));
    let doc = writer.finish();
    assert_decoded_prints(Doc { ..doc }, PrintOptions::default());
    assert_eq!(doc.print(PrintOptions::default()), "");
}

#[test]
fn conditional_indentation_projection_and_wire() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("a");
    writer.line_suffix(|w| w.text("S"));
    write_flat(&mut writer, |w| {
        w.indent_if_break_with_options(IndentIfBreakOptions::default(), |w| {
            w.line_suffix_boundary();
            w.text("x");
        })
    });
    let doc = writer.finish();
    assert_decoded_prints(Doc { ..doc }, PrintOptions::default());
    assert_eq!(doc.print(PrintOptions::default()), "aS\nx");

    let mut writer = Writer::new(&allocator);
    let group = writer.named_group(false, |w| w.text("g"));
    writer.literal_line();
    writer.text("a");
    writer.line_suffix(|w| w.text("S"));
    let options = IndentIfBreakOptions {
        target: ConditionTarget::Group(group),
        negate: true,
    };
    write_flat(&mut writer, |w| {
        w.indent_if_break_with_options(options, |w| {
            w.line_suffix_boundary();
            w.text("x");
        })
    });
    let doc = writer.finish();
    assert_decoded_prints(Doc { ..doc }, PrintOptions::default());
    assert_eq!(doc.print(PrintOptions::default()), "g\naS\n  x");

    let bytes = document_buffer(&[&[7, 2, 0, 0, 0, 0, 17, 4]], &[]);
    assert!(Doc::decode(&allocator, &bytes).is_err());
    let bytes = document_buffer(&[&[7, 1, 0, 0, 0, 0, 17, 3]], &[]);
    assert!(Doc::decode(&allocator, &bytes).is_err());
}

#[test]
fn dependent_indentation() {
    assert_eq!(
        dependent_document(PrintOptions::default()),
        "target = [first, second];"
    );

    let medium = PrintOptions {
        line_width: 16,
        ..PrintOptions::default()
    };
    assert_eq!(
        dependent_document(medium),
        "target = [\n  first,\n  second,\n];"
    );

    let narrow = PrintOptions {
        line_width: 8,
        ..medium
    };
    assert_eq!(
        dependent_document(narrow),
        "target =\n  [\n    first,\n    second,\n  ];"
    );

    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        ..narrow
    };
    assert_eq!(
        dependent_document(tabs),
        "target =\n\t[\n\t\tfirst,\n\t\tsecond,\n\t];"
    );
}

#[test]
fn indented_line_groups() {
    let allocator = Allocator::new();
    let separator = |writer: &mut Writer<'_>| writer.indent(Writer::line);
    let document = doc(&allocator, |writer| {
        writer.text("left");
        let id = writer.named_group(false, separator);
        writer.indent_if_break(id, |writer| writer.text("right"));
        writer.if_break_for(ConditionTarget::Group(id), "!");
    });
    assert!(document.can_break());
    assert!(!document.will_break());
    assert!(document.root.try_flat().is_none());

    let wide = PrintOptions {
        line_width: 10,
        ..PrintOptions::default()
    };
    let narrow = PrintOptions {
        line_width: 9,
        ..wide
    };
    assert_decoded_prints(Doc { ..document }, wide);
    assert_decoded_prints(Doc { ..document }, narrow);
    assert_eq!(Doc { ..document }.print(wide), "left right");
    assert_eq!(Doc { ..document }.print(narrow), "left\n  right!");
    assert_eq!(
        Doc { ..document }.remove_lines().print(narrow),
        "left right"
    );

    let imported = doc(&allocator, |writer| {
        let outer = writer.named_group(true, |_| {});
        writer.write_doc(&document);
        writer.if_break_for(ConditionTarget::Group(outer), "?");
    });
    assert_eq!(imported.print(PrintOptions::default()), "left right?");

    let suffix = doc(&allocator, |writer| {
        writer.text("a");
        writer.line_suffix(|writer| writer.text(" // c"));
        writer.named_group(false, separator);
        writer.line_suffix_boundary();
        writer.text("b");
    });
    assert_decoded_prints(Doc { ..suffix }, wide);
    assert_eq!(suffix.print(wide), "a // c\n  b");
}

#[test]
fn named_group_scopes() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let first = writer.named_group(true, |writer| {
        writer.text("first");
        writer.line();
        writer.text("second");
    });
    writer.hard_line();
    writer.named_group(false, |writer| writer.text("third"));
    writer.indent_if_break(first, |writer| {
        writer.hard_line();
        writer.text("last");
    });
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "first\nsecond\nthird\n  last"
    );

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let group = writer.next_group_id();
    let fragment = record(&mut writer, |writer| {
        writer.group_with_id(GroupRequest::Expanded, Some(group), |writer| {
            writer.text("first");
            writer.line();
            writer.text("second");
        })
    });
    assert!(fragment.try_flat().is_none());
    writer.write_fragment(fragment);
    writer.indent_if_break(group, |writer| {
        writer.hard_line();
        writer.text("last");
    });
    assert_eq!(
        writer.finish().print(PrintOptions {
            line_width: 8,
            ..PrintOptions::default()
        }),
        "first\nsecond\n  last"
    );
}

fn fill_document(parts: &[&str], width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let group = writer.next_group_id();
    writer.group_with_id(GroupRequest::Auto, Some(group), |writer| {
        writer.text("[");
        writer.indent(|writer| {
            writer.soft_line();
            writer.fill(|writer| {
                let mut parts = parts.iter().peekable();
                let mut first = true;
                while let Some(part) = parts.next() {
                    if !first {
                        writer.fill_entry(|writer| writer.line());
                    }
                    writer.fill_entry(|writer| {
                        writer.text(*part);
                        if parts.peek().is_some() {
                            writer.text(",");
                        } else {
                            writer.if_break_for(ConditionTarget::Group(group), ",");
                        }
                    });
                    first = false;
                }
            });
        });
        writer.soft_line();
        writer.text("]");
    });
    writer.text(";");
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn grouped_fill_document(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let group = writer.next_group_id();
    writer.group_with_id(GroupRequest::Auto, Some(group), |writer| {
        writer.text("[");
        writer.indent(|writer| {
            writer.soft_line();
            writer.fill(|writer| {
                writer.fill_entry(|writer| {
                    writer.group(false, |writer| {
                        writer.text("[a");
                        writer.line();
                        writer.text("b]");
                    });
                    writer.text(",");
                });
                writer.fill_entry(|writer| writer.line());
                writer.fill_entry(|writer| writer.text("x,"));
                writer.fill_entry(|writer| writer.line());
                writer.fill_entry(|writer| {
                    writer.text("y");
                    writer.if_break_for(ConditionTarget::Group(group), ",");
                });
            });
        });
        writer.soft_line();
        writer.text("]");
    });
    writer.text(";");
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

#[test]
fn text_fragments() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("first");
    writer.text("");
    writer.text(" second");
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "first second"
    );

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.literal_text("first\r\nsecond");
    let options = PrintOptions {
        line_ending: LineEnding::CrLf,
        ..PrintOptions::default()
    };
    assert_eq!(writer.finish().print(options), "first\r\nsecond");
}

#[test]
fn generated_text() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let source = String::from("source");
    writer.text(source.as_str());
    writer.text(format!(" {source}"));
    writer.text(" ");
    writer.text("x".repeat(32 * 1024));
    writer.text(String::from(" end"));
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        format!("source source {} end", "x".repeat(32 * 1024))
    );
}

#[test]
fn line_endings() {
    let lf = PrintOptions::default();
    assert_eq!(line_document(lf), "first\nsecond\n");

    let crlf = PrintOptions {
        line_ending: LineEnding::CrLf,
        ..lf
    };
    assert_eq!(line_document(crlf), "first\r\nsecond\r\n");

    let cr = PrintOptions {
        line_ending: LineEnding::Cr,
        ..lf
    };
    assert_eq!(line_document(cr), "first\rsecond\r");
}

#[test]
fn indentation() {
    let spaces = PrintOptions::default();
    assert_eq!(nested_document(spaces), "{\n  {\n    value;\n  }\n}\n");

    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        ..spaces
    };
    assert_eq!(nested_document(tabs), "{\n\t{\n\t\tvalue;\n\t}\n}\n");

    let zero = PrintOptions {
        indent_width: 0.try_into().unwrap(),
        ..spaces
    };
    assert_eq!(nested_document(zero), "{\n{\nvalue;\n}\n}\n");

    let crlf = PrintOptions {
        line_ending: LineEnding::CrLf,
        ..spaces
    };
    assert_eq!(
        nested_document(crlf),
        "{\r\n  {\r\n    value;\r\n  }\r\n}\r\n"
    );
}

#[test]
fn pending_whitespace() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("first");
    writer.space();
    writer.hard_line();
    writer.indent(|writer| {
        writer.hard_line();
        writer.space();
        writer.hard_line();
        writer.text("last");
        writer.space();
    });
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "first\n\n\n  last "
    );
}

#[test]
fn standard_line_spaces() {
    let adjacent_lines = |writer: &mut Writer<'_>| {
        writer.group(false, |writer| {
            writer.text("a");
            writer.line();
            writer.line();
            writer.text("b");
        });
    };
    let adjacent = flat_width_document(3, adjacent_lines);
    assert_eq!(adjacent, "a  b");

    let following = flat_width_document(6, |writer| {
        adjacent_lines(writer);
        writer.group(false, |writer| {
            writer.text("c");
            writer.line();
            writer.text("d");
        });
    });
    assert_eq!(following, "a  bc\nd");

    let trailing = flat_width_document(3, |writer| {
        writer.group(false, |writer| {
            writer.text("a");
            writer.line();
        });
    });
    assert_eq!(trailing, "a ");

    let projected = flat_width_document(3, |writer| {
        let lines = record(writer, |writer| {
            writer.line();
            writer.line();
        });
        writer.text("a");
        writer.write_flat_fragment(lines.try_flat().unwrap());
        writer.text("b");
    });
    assert_eq!(projected, "a  b");

    let fragments = flat_width_document(3, |writer| {
        let line = record(writer, Writer::line);
        writer.group(false, |writer| {
            writer.text("a");
            writer.write_fragment(line);
            writer.write_fragment(line);
            writer.text("b");
        });
    });
    assert_eq!(fragments, "a  b");
}

#[test]
fn literal_spaces() {
    let lines = flat_width_document(3, |writer| {
        writer.group(false, |writer| {
            writer.text("a");
            writer.space();
            writer.line();
            writer.space();
            writer.line();
            writer.space();
            writer.text("b");
        });
    });
    assert_eq!(lines, "a\n\n b");

    let text = flat_width_document(3, |writer| {
        writer.text("a");
        writer.space();
        writer.text(" ");
        writer.space();
        writer.text("b");
    });
    assert_eq!(text, "a   b");

    let raw = flat_width_document(80, |writer| {
        writer.text("a");
        writer.space();
        writer.text("  ");
        writer.text("b");
    });
    assert_eq!(raw, "a   b");
}

#[test]
fn standard_line_whitespace() {
    let ordinary = flat_width_document(80, |writer| {
        writer.text("a  \t");
        writer.hard_line();
        writer.text("b");
    });
    assert_eq!(ordinary, "a\nb");

    let literal = flat_width_document(80, |writer| {
        writer.text("a  \t");
        writer.literal_line();
        writer.text("b");
    });
    assert_eq!(literal, "a  \t\nb");

    let aligned = flat_width_document(80, |writer| {
        writer.indent(|writer| {
            writer.hard_line();
            writer.text("a  ");
            writer.literal_line_with_indent();
            writer.text("b");
        });
    });
    assert_eq!(aligned, "\n  a  \n  b");

    let pending_indent = flat_width_document(80, |writer| {
        writer.text("a");
        writer.indent(Writer::hard_line);
        writer.literal_line();
        writer.text("b");
    });
    assert_eq!(pending_indent, "a\n  \nb");

    let terminal_indent = flat_width_document(80, |writer| {
        writer.text("a");
        writer.indent(Writer::hard_line);
    });
    assert_eq!(terminal_indent, "a\n  ");
}

fn rich_indentation_document(options: PrintOptions, write: impl FnOnce(&mut Writer<'_>)) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    write(&mut writer);
    let doc = writer.finish();
    assert_decoded_prints(Doc { ..doc }, options);
    doc.print(options)
}

#[test]
fn indentation_choices() {
    let allocator = Allocator::new();
    let spaces = PrintOptions {
        line_width: 5,
        ..PrintOptions::default()
    };
    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        indent_width: 1.try_into().unwrap(),
        ..spaces
    };
    let zero = PrintOptions {
        indent_width: 0.try_into().unwrap(),
        ..tabs
    };
    let wide = PrintOptions {
        line_width: 20,
        indent_width: 64.try_into().unwrap(),
        ..spaces
    };

    let document = doc(&allocator, |w| {
        let short = record(w, |w| w.text("x"));
        let long = record(w, |w| w.text("value"));
        let line = record(w, |w| {
            w.break_parent();
            w.text("!");
        });
        let choice = record(w, |w| w.if_indent_width(0..=0, line, short));
        w.group(false, |w| {
            w.text("a");
            w.line();
            w.if_indent_width(0..=1, choice, long);
        });
    });
    assert!(document.will_break());
    assert!(document.any_text(|text| text == "x"));
    assert!(document.any_text(|text| text == "value"));
    for options in [spaces, tabs, zero, wide] {
        assert_decoded_prints(Doc { ..document }, options);
    }
    assert_eq!(Doc { ..document }.print(spaces), "a\nvalue");
    assert_eq!(Doc { ..document }.print(tabs), "a x");
    assert_eq!(Doc { ..document }.print(zero), "a\n!");
    assert_eq!(document.print(wide), "a value");

    let projected = doc(&allocator, |w| {
        let first = record(w, |w| {
            w.text("a");
            w.line();
            w.text("b");
        });
        let other = record(w, |w| w.text("other"));
        write_flat(w, |w| w.if_indent_width(2..=63, first, other));
    });
    assert!(!projected.can_break());
    assert_decoded_prints(Doc { ..projected }, spaces);
    assert_decoded_prints(Doc { ..projected }, wide);
    assert_eq!(Doc { ..projected }.print(spaces), "a b");
    assert_eq!(projected.print(wide), "other");
}

#[test]
fn indentation_choice_rewrites() {
    let allocator = Allocator::new();
    let spaces = PrintOptions::default();
    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        indent_width: 1.try_into().unwrap(),
        ..spaces
    };

    let shared = doc(&allocator, |w| {
        let slot = w.interpolation_slot(0);
        let left = record(w, |w| {
            w.text("left");
            w.line();
            w.write_fragment(slot);
        });
        let right = record(w, |w| {
            w.text("right");
            w.line();
            w.write_fragment(slot);
        });
        write_flat(w, |w| w.if_indent_width(2..=4, left, right));
    });
    assert!(shared.has_interpolation_slots(1));
    let resolved = doc(&allocator, |w| {
        let value = record(w, |w| w.text("x"));
        let contents = w.interpolate(&shared, &[value]).unwrap();
        w.write_fragment(contents);
    })
    .clean();
    assert_eq!(Doc { ..resolved }.print(spaces), "left x");
    assert_eq!(resolved.print(tabs), "right x");

    let guest = doc(&allocator, |w| {
        let id = w.named_group(false, |w| w.text("x"));
        let yes = record(w, |w| w.if_flat_for(ConditionTarget::Group(id), "!"));
        let no = record(w, |w| w.text("?"));
        w.if_indent_width(2..=4, yes, no);
    });
    let imported = doc(&allocator, |w| {
        let outer = w.named_group(true, |_| {});
        w.write_doc(&guest);
        w.if_break_for(ConditionTarget::Group(outer), ".");
    });
    assert_decoded_prints(Doc { ..imported }, spaces);
    assert_eq!(Doc { ..imported }.print(spaces), "x!.");
    assert_eq!(imported.print(tabs), "x?.");

    let removed = doc(&allocator, |w| {
        let yes = record(w, |w| {
            w.text("a");
            w.line();
            w.text("b");
        });
        let no = record(w, |w| w.text("c"));
        w.if_indent_width(2..=4, yes, no);
    })
    .remove_lines();
    assert_eq!(Doc { ..removed }.print(spaces), "a b");
    assert_eq!(removed.print(tabs), "c");
}

#[test]
fn measured_group_choices() {
    let allocator = Allocator::new();
    let document = doc(&allocator, |writer| {
        let ((body, ()), groups) = writer
            .observe_breaks(|writer| {
                writer.record_with_value(|writer| {
                    writer.retain_group_break(|writer| {
                        writer.text("a");
                        writer.line();
                        writer.text("b");
                        Ok::<_, ()>(())
                    })
                })
            })
            .unwrap();
        let original = record(writer, |w| {
            w.text("long: ");
            w.write_fragment(body);
        });
        let short = record(writer, |w| {
            w.text("> ");
            w.write_fragment(body);
        });
        writer.if_measured_break(groups, short, original);
    });
    assert!(!document.will_break());
    let imported = doc(&allocator, |writer| {
        writer.named_group(true, |_| {});
        writer.write_doc(&document);
    });
    let wide = PrintOptions::default();
    let narrow = PrintOptions {
        line_width: 5,
        ..wide
    };
    for options in [wide, narrow] {
        assert_decoded_prints(Doc { ..imported }, options);
    }
    assert_eq!(Doc { ..imported }.print(wide), "long: a b");
    // The short prefix would now fit with a flat group. Retain the break
    // that selected it in the first place.
    assert_eq!(imported.print(narrow), "> a\nb");
}

#[test]
fn space_indentation() {
    let allocator = Allocator::new();
    let spaces = PrintOptions::default();
    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        indent_width: 4.try_into().unwrap(),
        ..spaces
    };
    let zero = PrintOptions {
        indent_width: 0.try_into().unwrap(),
        ..tabs
    };

    let nested = doc(&allocator, |w| {
        w.indent_spaces(|w| {
            w.align_spaces(2, |w| {
                w.indent(|w| {
                    w.hard_line();
                    w.text("x");
                });
            });
            w.hard_line();
            w.text("y");
        });
    });
    for options in [spaces, tabs, zero] {
        assert_decoded_prints(Doc { ..nested }, options);
    }
    assert_eq!(Doc { ..nested }.print(spaces), "\n      x\n  y");
    assert_eq!(Doc { ..nested }.print(tabs), "\n      \tx\n    y");
    assert_eq!(nested.print(zero), "\n   \tx\n y");

    let aligned = rich_indentation_document(tabs, |w| {
        w.align_spaces(2, |w| {
            w.align(3, |w| {
                w.indent(|w| {
                    w.hard_line();
                    w.text("x");
                });
                w.hard_line();
                w.text("y");
            });
        });
    });
    assert_eq!(aligned, "\n  \t\tx\n     y");

    let prefix = rich_indentation_document(tabs, |w| {
        w.align_spaces(3, |w| {
            w.align_text("> ", |w| {
                w.hard_line();
                w.text("x");
            });
        });
    });
    assert_eq!(prefix, "\n   > x");

    let unaligned = rich_indentation_document(tabs, |w| w.align_spaces(0, Writer::hard_line));
    assert_eq!(unaligned, "\n");

    let limit = usize::from(u16::MAX);
    let compact = doc(&allocator, |w| w.align_spaces(limit, Writer::hard_line));
    let encoded = Doc { ..compact }.encode();
    assert!(encoded.len() < limit);
    let decoded = Doc::decode(&allocator, &encoded).unwrap();
    assert_eq!(decoded.print(tabs).len(), 1 + limit);

    let wide = doc(&allocator, |w| w.align_spaces(limit + 1, Writer::hard_line));
    assert_decoded_prints(Doc { ..wide }, tabs);
    assert_eq!(wide.print(tabs).len(), 2 + limit);
}

#[test]
fn responsive_indentation() {
    let allocator = Allocator::new();
    let spaces = PrintOptions {
        indent_width: 4.try_into().unwrap(),
        line_width: 5,
        ..PrintOptions::default()
    };
    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        ..spaces
    };
    let zero = PrintOptions {
        indent_width: 0.try_into().unwrap(),
        ..spaces
    };

    let absolute = doc(&allocator, |w| {
        w.indent(|w| {
            w.absolute_indent_prefix(" \t", |w| {
                w.hard_line();
                w.text("x");
            });
            w.absolute_indent_prefix("", |w| {
                w.hard_line();
                w.text("y");
            });
        });
    });
    assert!(absolute.any_text(|s| s == " \t"));
    for options in [spaces, tabs, zero] {
        assert_decoded_prints(Doc { ..absolute }, options);
    }
    assert_eq!(Doc { ..absolute }.print(spaces), "\n    x\ny");
    assert_eq!(Doc { ..absolute }.print(tabs), "\n\tx\ny");
    assert_eq!(absolute.clean().print(zero), "\n  x\ny");

    let aligned = doc(&allocator, |w| {
        w.indent_or_align(2, |w| {
            w.hard_line();
            w.text("x");
        });
    });
    for options in [spaces, tabs, zero] {
        assert_decoded_prints(Doc { ..aligned }, options);
    }
    assert_eq!(Doc { ..aligned }.print(spaces), "\n  x");
    assert_eq!(Doc { ..aligned }.print(tabs), "\n\tx");
    assert_eq!(aligned.clean().print(zero), "\n  x");

    let nested = doc(&allocator, |w| {
        w.indent_remainder(2, |w| {
            w.indent(|w| {
                w.hard_line();
                w.text("x");
            });
        });
    });
    for options in [spaces, tabs, zero] {
        assert_decoded_prints(Doc { ..nested }, options);
    }
    assert_eq!(Doc { ..nested }.print(spaces), "\n      x");
    assert_eq!(Doc { ..nested }.print(tabs), "\n\tx");
    assert_eq!(nested.clean().print(zero), "\nx");

    let padded = doc(&allocator, |w| {
        w.group(false, |w| {
            w.text("?");
            w.indent_padding(1);
            w.text("a");
            w.line();
            w.text("b");
        });
    });
    for options in [spaces, tabs, zero] {
        assert_decoded_prints(Doc { ..padded }, options);
    }
    assert_eq!(Doc { ..padded }.print(spaces), "?   a\nb");
    assert_eq!(Doc { ..padded }.print(tabs), "?\ta b");
    assert_eq!(Doc { ..padded }.print(zero), "? a b");

    let projected = doc(&allocator, |w| {
        w.write_flat_fragment(padded.root.try_flat().unwrap())
    });
    assert_decoded_prints(Doc { ..projected }, spaces);
    assert_eq!(Doc { ..projected }.print(spaces), "?   a b");
    assert_eq!(projected.clean().print(tabs), "?\ta b");
}

#[test]
fn root_indentation() {
    let allocator = Allocator::new();
    let spaces = PrintOptions::default();
    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        ..spaces
    };

    let nested = doc(&allocator, |w| {
        w.align(1, |w| {
            w.mark_as_root(|w| {
                w.indent(|w| {
                    w.mark_as_root(|w| {
                        w.dedent_to_root(|w| w.dedent_to_root(Writer::hard_line));
                        w.text("outer");
                        w.line_suffix(|w| {
                            w.literal_line();
                            w.text("inner");
                        });
                    });
                });
            });
        });
        w.hard_line();
        w.text("next");
    });
    assert!(!nested.root.rich_indent(IndentStyle::Tab));
    for options in [spaces, tabs] {
        assert_decoded_prints(Doc { ..nested }, options);
    }
    assert_eq!(Doc { ..nested }.print(spaces), "\n outer\n   inner\nnext");
    assert_eq!(nested.print(tabs), "\n outer\n\t\tinner\nnext");

    let absolute = doc(&allocator, |w| {
        w.align(1, |w| {
            w.mark_as_root(|w| {
                w.absolute_indent(3, |w| {
                    w.hard_line();
                    w.text("x");
                    w.literal_line();
                    w.text("y");
                });
            });
        });
    });
    assert_eq!(Doc { ..absolute }.print(spaces), "\n    x\ny");
    assert_eq!(absolute.print(tabs), "\n\t\t\tx\ny");
}

#[test]
fn rich_indentation() {
    let spaces = PrintOptions::default();
    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        ..spaces
    };

    let allocator = Allocator::new();
    let reset = doc(&allocator, |w| {
        w.indent(|w| {
            w.dedent_to_root(|w| {
                w.hard_line();
                w.text("root");
            });
            w.hard_line();
            w.text("outer");
        });
    });
    assert!(!reset.root.rich_indent(IndentStyle::Tab));
    assert_decoded_prints(Doc { ..reset }, tabs);
    assert_eq!(reset.print(tabs), "\nroot\n\touter");

    let output = rich_indentation_document(spaces, |w| {
        w.align_text("> ", |w| {
            w.hard_line();
            w.hard_line();
            w.text("x");
        })
    });
    assert_eq!(output, "\n>\n> x");

    let output = rich_indentation_document(tabs, |w| {
        w.align(2, |w| {
            w.align(5, |w| {
                w.dedent(|w| {
                    w.indent(|w| {
                        w.hard_line();
                        w.text("x");
                    })
                })
            })
        })
    });
    assert_eq!(output, "\n\t\tx");

    let output = rich_indentation_document(tabs, |w| {
        w.align(2, |w| {
            w.align_text("|", |w| {
                w.hard_line();
                w.text("x");
            })
        })
    });
    assert_eq!(output, "\n\t|x");

    let output = rich_indentation_document(spaces, |w| {
        w.align_text("世界", |w| {
            w.hard_line();
            w.text("x");
        })
    });
    assert_eq!(output, "\n世界x");

    let output = rich_indentation_document(spaces, |w| {
        w.indent(|w| {
            w.mark_as_root(|w| {
                w.dedent(|w| {
                    w.literal_line();
                    w.text("x");
                })
            })
        })
    });
    assert_eq!(output, "\n  x");

    let output = rich_indentation_document(spaces, |w| {
        w.indent(|w| {
            w.mark_as_root(|w| {
                w.align_text("> ", |w| {
                    w.mark_as_root(|w| {
                        w.dedent_to_root(|w| {
                            w.dedent_to_root(|w| {
                                w.hard_line();
                                w.text("x");
                            })
                        })
                    })
                })
            })
        })
    });
    assert_eq!(output, "\n  x");
}

#[test]
fn rich_indentation_absolute() {
    let spaces = PrintOptions::default();
    let zero = PrintOptions {
        indent_width: 0.try_into().unwrap(),
        ..spaces
    };
    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        ..spaces
    };

    let output = rich_indentation_document(spaces, |w| {
        w.indent(|w| {
            w.mark_as_root(|w| {
                w.align_text("> ", |w| {
                    w.mark_as_root(|w| {
                        w.absolute_indent(2, |w| {
                            w.hard_line();
                            w.text("x");
                        })
                    })
                })
            })
        })
    });
    assert_eq!(output, "\n  >   x");

    let output = rich_indentation_document(zero, |w| {
        w.mark_as_root(|w| {
            w.absolute_indent(3, |w| {
                w.hard_line();
                w.text("x");
            })
        })
    });
    assert_eq!(output, "\n   x");

    let output = rich_indentation_document(tabs, |w| {
        w.align_text("|", |w| {
            w.mark_as_root(|w| {
                w.absolute_indent(3, |w| {
                    w.hard_line();
                    w.text("x");
                })
            })
        })
    });
    assert_eq!(output, "\n|\t\tx");

    let output = rich_indentation_document(spaces, |w| {
        w.absolute_indent(6, |w| {
            w.mark_as_root(|w| {
                w.dedent(|w| {
                    w.hard_line();
                    w.text("x");
                    w.literal_line_without_break_parent();
                    w.text("y");
                });
            });
        });
    });
    assert_eq!(output, "\n    x\n      y");

    let output = rich_indentation_document(spaces, |w| {
        w.mark_as_root(|w| {
            w.absolute_indent(6, |w| {
                w.align(3, |w| {
                    w.dedent(|w| {
                        w.hard_line();
                        w.text("x");
                    });
                });
            });
        });
    });
    assert_eq!(output, "\n      x");

    let output = rich_indentation_document(tabs, |w| {
        w.mark_as_root(|w| {
            w.absolute_indent(7, |w| {
                w.dedent(|w| {
                    w.hard_line();
                    w.text("x");
                    w.dedent(|w| {
                        w.dedent(|w| {
                            w.hard_line();
                            w.text("y");
                        });
                    });
                });
            });
        });
    });
    assert_eq!(output, "\n\t\t\tx\n y");
}

#[test]
fn rich_indentation_suffix_and_identity() {
    let options = PrintOptions::default();
    let output = rich_indentation_document(options, |w| {
        w.align(3, |w| {
            w.align_text("", |w| {
                w.align(0, |w| {
                    w.dedent(|w| {
                        w.hard_line();
                        w.text("x");
                    })
                })
            })
        })
    });
    assert_eq!(output, "\nx");

    let output = rich_indentation_document(options, |w| {
        w.align_text("> ", |w| {
            w.line_suffix(|w| {
                w.hard_line();
                w.text("suffix");
            });
            w.hard_line();
            w.text("next");
        })
    });
    assert_eq!(output, "\n> suffix\n> next");
}

#[test]
fn rich_indentation_layout_and_codec() {
    let narrow = PrintOptions {
        line_width: 4,
        ..PrintOptions::default()
    };
    let output = rich_indentation_document(narrow, |w| {
        w.align_text("界", |w| {
            w.hard_line();
            w.group(false, |w| {
                w.text("a");
                w.line();
                w.text("b");
            });
        })
    });
    assert_eq!(output, "\n界a\n界b");

    let windows = PrintOptions {
        line_ending: LineEnding::CrLf,
        ..PrintOptions::default()
    };
    let output = rich_indentation_document(windows, |w| {
        w.align_text(">\n", |w| {
            w.hard_line();
            w.text("x");
        })
    });
    assert_eq!(output, "\r\n>\nx");

    let output = rich_indentation_document(PrintOptions::default(), |w| {
        let contents = record(w, |w| {
            w.align_text("|", |w| {
                w.hard_line();
                w.text("x");
            })
        });
        let state = record(w, |w| w.text("fallback"));
        w.write_group_with_states(GroupRequest::Auto, None, contents, state, &[]);
    });
    assert_eq!(output, "\n|x");

    let allocator = Allocator::new();
    let bad_utf8 = document_buffer(&[&[23, 0, 0, 0, 0, 1, 0, 0, 0, 17, 23]], &[0xff]);
    assert!(Doc::decode(&allocator, &bad_utf8).is_err());
    let bad_end = document_buffer(&[&[24, 17, 25]], &[]);
    assert!(Doc::decode(&allocator, &bad_end).is_err());
    let bad_range = document_buffer(&[&[23, 1, 0, 0, 0, 1, 0, 0, 0, 17, 23]], &[]);
    assert!(Doc::decode(&allocator, &bad_range).is_err());
    let no_op = document_buffer(
        &[&[
            6, 0, 0, 0, 0, 4, 2, 2, 0, 0, 0, 0, 0, 1, 0, 0, 0, 17, 4, 17, 6,
        ]],
        b"x",
    );
    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        ..PrintOptions::default()
    };
    assert_eq!(
        Doc::decode(&allocator, &no_op).unwrap().print(tabs),
        "\n\tx"
    );
}

#[test]
fn deep_indentation() {
    let allocator = Allocator::new();
    let mut elements = vec![Instruction::StartIndent; 1025];
    elements.push(Instruction::HardLine);
    elements.push(Instruction::text(super::text::Text::new("value")));
    elements.extend(std::iter::repeat_n(Instruction::EndIndent, 1025));
    let document = Doc {
        allocator: &allocator,
        root: super::transform::summarize(&allocator, elements),
        group_count: 0,
        label_data: &[],
    };
    let options = PrintOptions {
        indent_width: 64.try_into().unwrap(),
        ..PrintOptions::default()
    };
    let output = document.print(options);
    assert_eq!(output.len(), 1 + 1025 * 64 + "value".len());
    assert!(output.starts_with('\n'));
    assert!(output.ends_with("value"));
    assert!(
        output[1..output.len() - "value".len()]
            .bytes()
            .all(|byte| byte == b' ')
    );
}

#[test]
fn literal_lines() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("{");
    writer.indent(|writer| {
        writer.hard_line();
        writer.text("/* first");
        writer.space();
        writer.literal_line();
        writer.text(" original */");
        writer.hard_line();
        writer.text("value;");
    });
    writer.hard_line();
    writer.text("}");
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "{\n  /* first \n original */\n  value;\n}"
    );
}

#[test]
fn line_break_requests() {
    let allocator = Allocator::new();
    let wide = PrintOptions::default();
    let narrow = PrintOptions {
        line_width: 0,
        ..wide
    };

    let doc = line_request_document(&allocator, Writer::hard_line_without_break_parent);
    assert_eq!(doc.print(wide), "a\nb cF");

    let doc = line_request_document(&allocator, Writer::literal_line_without_break_parent);
    assert_eq!(doc.print(wide), "a\nb cF");

    let doc = line_request_document(&allocator, Writer::hard_line_without_break_parent);
    assert_eq!(doc.print(narrow), "a\nb\ncB");

    let doc = line_request_document(&allocator, Writer::literal_line_without_break_parent);
    assert_eq!(doc.print(narrow), "a\nb\ncB");

    let doc = line_request_document(&allocator, |writer| {
        writer.hard_line_without_break_parent();
        writer.break_parent();
    });
    assert_eq!(doc.print(wide), "a\nb\ncB");

    let doc = line_request_document(&allocator, |writer| {
        writer.literal_line_without_break_parent();
        writer.break_parent();
    });
    assert_eq!(doc.print(wide), "a\nb\ncB");

    let doc = indented_line_doc(&allocator, Writer::hard_line_without_break_parent);
    assert_eq!(doc.print(wide), "a\n  bF");

    let doc = indented_line_doc(&allocator, Writer::literal_line_without_break_parent);
    assert_eq!(doc.print(wide), "a \nbF");

    let mut writer = Writer::new(&allocator);
    let hard = record(&mut writer, Writer::hard_line_without_break_parent);
    assert!(hard.can_break());
    assert!(hard.has_intrinsic_lines());
    assert!(!hard.preferred_breaks());
    assert!(hard.try_flat().is_none());

    let literal = record(&mut writer, Writer::literal_line_without_break_parent);
    assert!(literal.can_break());
    assert!(literal.has_intrinsic_lines());
    assert!(!literal.preferred_breaks());
    assert!(literal.try_flat().is_none());
}

#[test]
fn group_continuation() {
    assert_eq!(pair_document("aa", "bb", 9), "[aa, bb];");

    assert_eq!(pair_document("aa", "bb", 8), "[\n  aa,\n  bb,\n];");

    assert_eq!(nested_group_document(11), "[\n  [aa, bb],\n  tail,\n]");

    assert_eq!(
        nested_group_document(10),
        "[\n  [\n    aa,\n    bb,\n  ],\n  tail,\n]"
    );
}

#[test]
fn group_breaks() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.text("a");
        writer.line();
        writer.group(true, |writer| {
            writer.text("b");
            writer.line();
            writer.text("c");
        });
    });
    assert_eq!(writer.finish().print(PrintOptions::default()), "a\nb\nc");

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.text("a");
        writer.space();
        writer.line();
        writer.text("b");
    });
    assert_eq!(
        writer.finish().print(PrintOptions {
            line_width: 3,
            ..PrintOptions::default()
        }),
        "a\nb"
    );
}

fn literal_space_continuation(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.text("(");
        writer.indent(|writer| {
            writer.soft_line();
            writer.text("aaa");
        });
        writer.soft_line();
        writer.text(")");
    });
    writer.text(" ");
    writer.soft_line();
    writer.text("rest");
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn literal_space_fill(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("aa");
    writer.text(" ");
    writer.fill(|writer| {
        writer.fill_entry(|writer| writer.text("b"));
        writer.fill_entry(Writer::line);
        writer.fill_entry(|writer| writer.text("c"));
    });
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn literal_space_candidate(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let candidate = record(&mut writer, |writer| {
        writer.group_with_request(GroupRequest::Expanded, |writer| {
            writer.soft_line();
            writer.text("b");
        });
    });
    let fallback = record(&mut writer, |writer| writer.text("F"));
    writer.text("aaa");
    writer.text(" ");
    writer.write_alternatives(&[candidate], fallback);
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

#[test]
fn literal_space_gap_measurement() {
    assert_eq!(literal_space_continuation(6), "(aaa)\nrest");

    assert_eq!(literal_space_continuation(5), "(\n  aaa\n)\nrest");

    assert_eq!(literal_space_fill(6), "aa b c");

    assert_eq!(literal_space_fill(5), "aa b\nc");

    assert_eq!(literal_space_candidate(5), "aaa\nb");

    assert_eq!(literal_space_candidate(4), "aaa\nb");

    assert_eq!(literal_space_candidate(3), "aaa F");
}

fn literal_space_retry_continuation(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let first = record(&mut writer, |writer| {
        writer.text("x");
        writer.text(" ");
        writer.text("too long");
    });
    let second = record(&mut writer, |writer| {
        writer.text("b");
        writer.text(" ");
    });
    let fallback = record(&mut writer, |writer| writer.text("F"));
    writer.text("a");
    writer.text(" ");
    writer.write_alternatives(&[first, second], fallback);
    writer.group(false, |writer| {
        writer.soft_line();
        writer.if_flat("c");
        writer.if_break("C");
    });
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

#[test]
fn literal_space_gap_selection_boundaries() {
    assert_eq!(literal_space_retry_continuation(5), "a b c");

    assert_eq!(literal_space_retry_continuation(4), "a b\nC");

    assert_eq!(literal_space_retry_continuation(3), "a F\nC");
}

#[test]
fn literal_space_projection() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let gap = record(&mut writer, |writer| {
        writer.space();
        writer.text(" ");
    });
    assert!(gap.try_neutral().is_some());
    writer.text("a");
    writer.write_neutral_fragment(gap.try_neutral().unwrap());
    writer.text("b");
    assert_eq!(writer.finish().print(PrintOptions::default()), "a  b");

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let gap = record(&mut writer, |writer| {
        writer.text(" ");
        writer.line();
    });
    assert!(gap.try_flat().is_some());
    writer.text("a");
    writer.write_flat_fragment(gap.try_flat().unwrap());
    writer.text("b");
    assert_eq!(writer.finish().print(PrintOptions::default()), "a  b");
}

#[test]
fn line_suffixes() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.text("a");
        writer.line_suffix(|writer| write_comment_suffix(writer, "// comment"));
        writer.text(",");
        writer.line();
        writer.text("b");
    });
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "a, // comment\nb"
    );

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("a");
    writer.line_suffix(|writer| write_comment_suffix(writer, "// last"));
    assert_eq!(writer.finish().print(PrintOptions::default()), "a // last");
}

#[test]
fn line_suffix_boundaries() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("a");
    writer.line_suffix_boundary();
    writer.text("b");
    assert_eq!(writer.finish().print(PrintOptions::default()), "ab");

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("a");
    writer.line_suffix(|writer| write_comment_suffix(writer, "// first"));
    writer.line_suffix_boundary();
    writer.line_suffix(|writer| write_comment_suffix(writer, "// second"));
    writer.hard_line();
    writer.text("b");
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "a // first\n // second\nb"
    );

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("a");
    writer.line_suffix(|writer| write_comment_suffix(writer, "// first"));
    writer.group(false, |writer| {
        writer.if_break("(");
        writer.line_suffix_boundary();
        writer.text("b");
        writer.line();
        writer.text("c");
        writer.if_break(")");
    });
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "a( // first\nb\nc)"
    );
}

#[test]
fn line_suffix_documents() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("a");
    writer.line_suffix(|writer| writer.text("c"));
    writer.text("b");
    assert_eq!(writer.finish().print(PrintOptions::default()), "abc");

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.text("a");
        writer.line_suffix(|writer| writer.text("// long suffix"));
        writer.line();
        writer.text("b");
    });
    let narrow = PrintOptions {
        line_width: 4,
        ..PrintOptions::default()
    };
    assert_eq!(writer.finish().print(narrow), "a b// long suffix");

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("a");
    writer.line_suffix(|writer| {
        writer.text("x");
        writer.line_suffix(|writer| writer.text("y"));
        writer.text("z");
    });
    writer.text("b");
    assert_eq!(writer.finish().print(PrintOptions::default()), "abxzy");
}

#[test]
fn line_suffix_contexts() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.text("a");
        writer.line_suffix(|writer| {
            writer.if_break("B");
            writer.if_flat("F");
        });
    });
    writer.group(true, |writer| {
        writer.text("b");
        writer.hard_line();
        writer.text("c");
    });
    assert_eq!(writer.finish().print(PrintOptions::default()), "abF\nc");

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.indent(|writer| {
        writer.line_suffix(|writer| {
            writer.text("x");
            writer.hard_line();
            writer.text("y");
        });
    });
    writer.text("a");
    writer.hard_line();
    writer.text("b");
    assert_eq!(writer.finish().print(PrintOptions::default()), "ax\n  y\nb");
}

#[test]
fn line_suffix_remeasurement() {
    let allocator = Allocator::new();
    let wide = PrintOptions::default();
    let narrow = PrintOptions {
        line_width: 2,
        ..wide
    };
    let exact = PrintOptions {
        line_width: 3,
        ..wide
    };
    for line in [
        Writer::hard_line_without_break_parent,
        Writer::literal_line_without_break_parent,
    ] {
        let print = |options| {
            doc(&allocator, |writer| {
                writer.group(false, |writer| {
                    writer.text("a");
                    writer.line_suffix(|writer| {
                        writer.group(false, |writer| {
                            writer.text("(");
                            writer.soft_line();
                            writer.text(")");
                        });
                    });
                    line(writer);
                });
            })
            .print(options)
        };
        assert_eq!(print(narrow), "a(\n)\n");
        assert_eq!(print(exact), "a()\n");
        assert_eq!(print(wide), "a()\n");

        let document = doc(&allocator, |writer| {
            writer.group(false, |writer| {
                writer.text("a");
                line(writer);
            });
        });
        assert_eq!(document.print(narrow), "a\n");
    }
}

#[test]
fn flat_line_suffix_boundaries() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("a");
    writer.line_suffix(|writer| write_comment_suffix(writer, "// first"));
    write_flat(&mut writer, |writer| {
        writer.line_suffix_boundary();
        writer.text("b");
    });
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "a // first\nb"
    );

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let fragment = record(&mut writer, |writer| {
        writer.line_suffix_boundary();
        writer.text("b");
    });
    writer.text("a");
    writer.line_suffix(|writer| write_comment_suffix(writer, "// first"));
    writer.write_flat_fragment(fragment.try_flat().unwrap());
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "a // first\nb"
    );
}

fn suffix_continuation_document(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let suffix = record(&mut writer, |writer| {
        writer.hard_line();
        writer.group(false, |writer| {
            writer.text("xx");
            writer.line();
            writer.text("yy");
        });
        writer.if_break("B");
        writer.if_flat("F");
    });
    writer.group(false, |writer| {
        writer.text("a");
        writer.line_suffix(|writer| writer.write_fragment(suffix));
    });
    writer.indent(|writer| {
        writer.group(false, |writer| {
            writer.line_suffix(|writer| {
                writer.if_break("BBBB");
                writer.if_flat("F");
                writer.text("p");
                writer.line();
                writer.text("q");
            });
        });
    });
    writer.text("b");
    writer.hard_line();
    writer.text("c");
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

#[test]
fn line_suffix_continuations() {
    assert_eq!(suffix_continuation_document(80), "ab\nxx yyBFp q\nc");

    assert_eq!(suffix_continuation_document(10), "ab\nxx yyBFp q\nc");

    assert_eq!(suffix_continuation_document(9), "ab\nxx\nyyBFp q\nc");
}

#[test]
fn display_columns() {
    assert_eq!(pair_document("世界", "a", 10), "[世界, a];");

    assert_eq!(pair_document("世界", "a", 9), "[\n  世界,\n  a,\n];");

    assert_eq!(pair_document("é", "a", 7), "[é, a];");

    assert_eq!(pair_document("é", "a", 6), "[\n  é,\n  a,\n];");
}

fn clean_parts_width(parts: &[&str]) -> Option<usize> {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer
        .write_with_clean_text_width(|writer| {
            for part in parts {
                writer.literal_text(*part);
            }
            Ok::<_, ()>(())
        })
        .unwrap()
}

fn clean_fragment_width<'a>(writer: &mut Writer<'a>, fragment: Fragment<'a>) -> Option<usize> {
    writer
        .write_with_clean_text_width(|writer| {
            writer.write_fragment(fragment);
            Ok::<_, ()>(())
        })
        .unwrap()
}

fn repeat_fragment<'a>(
    writer: &mut Writer<'a>,
    mut fragment: Fragment<'a>,
    levels: usize,
) -> Fragment<'a> {
    for _ in 0..levels {
        fragment = record(writer, |writer| {
            writer.write_fragment(fragment);
            writer.write_fragment(fragment);
        });
    }
    fragment
}

#[test]
fn complete_text_measurement() {
    assert_eq!(clean_parts_width(&["ASCII", "\u{7f}"]), Some(6));
    assert_eq!(clean_parts_width(&["é\u{7f}"]), Some(2));
    assert_eq!(clean_parts_width(&["a\u{7f}", "é"]), Some(3));
    assert_eq!(clean_parts_width(&["👩", "\u{200d}", "💻"]), Some(2));
    assert_eq!(clean_parts_width(&["©", "\u{fe0f}"]), Some(2));
    assert_eq!(clean_parts_width(&["🇺", "🇸"]), Some(2));
    assert_eq!(clean_parts_width(&["é", "\n"]), None);

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let middle = record(&mut writer, |writer| writer.text("\u{200d}"));
    let width = writer
        .write_with_clean_text_width(|writer| {
            writer.text("👩");
            writer.write_fragment(middle);
            writer.text("💻");
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_eq!(width, Some(2));

    let text = record(&mut writer, |writer| writer.text("👩\u{200d}💻"));
    assert_eq!(clean_fragment_width(&mut writer, text), Some(2));

    let expanded = writer.group_fragment(true, text);
    assert_eq!(clean_fragment_width(&mut writer, expanded), None);

    let id = writer.next_group_id();
    let group = writer.begin_group(GroupRequest::Auto, Some(id));
    let width = writer
        .write_with_clean_text_width(|w| {
            w.indent(Writer::line);
            w.end_group(group);
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_eq!(width, None);

    let text = record(&mut writer, |writer| writer.text("ab"));
    // Aggregated ASCII widths remain exact above u16::MAX.
    let shared = repeat_fragment(&mut writer, text, 15);
    assert_eq!(clean_fragment_width(&mut writer, shared), Some(65_536));

    let text = record(&mut writer, |writer| writer.text("🇺"));
    let shared = repeat_fragment(&mut writer, text, 2);
    assert_eq!(clean_fragment_width(&mut writer, shared), Some(4));

    let mut middle = record(&mut writer, |writer| writer.text("\u{200d}"));
    middle = record(&mut writer, |writer| writer.write_fragment(middle));
    middle = record(&mut writer, |writer| writer.write_fragment(middle));
    let width = writer
        .write_with_clean_text_width(|writer| {
            writer.text("👩");
            writer.write_fragment(middle);
            writer.text("💻");
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_eq!(width, Some(2));
}

#[test]
fn cached_text_columns() {
    assert_eq!(pair_document("لا", "a", 7), "[لا, a];");
    assert_eq!(pair_document("لا", "a", 6), "[\n  لا,\n  a,\n];");
    assert_eq!(pair_document("a\u{200d}bcd", "a", 10), "[a\u{200d}bcd, a];");
    assert_eq!(
        pair_document("a\u{200d}bcd", "a", 9),
        "[\n  a\u{200d}bcd,\n  a,\n];"
    );
    assert_eq!(pair_document("a\u{7f}b", "a", 9), "[a\u{7f}b, a];");
    assert_eq!(
        pair_document("a\u{7f}b", "a", 8),
        "[\n  a\u{7f}b,\n  a,\n];"
    );
    assert_eq!(pair_document("👩\u{200d}💻", "a", 8), "[👩\u{200d}💻, a];");

    assert_eq!(pair_document("a\u{2028}b", "c", 9), "[a\u{2028}b, c];");
    assert_eq!(
        pair_document("a\u{2028}b", "c", 8),
        "[\n  a\u{2028}b,\n  c,\n];"
    );

    assert_eq!(pair_document("a\u{2029}b", "c", 9), "[a\u{2029}b, c];");

    let tab = super::text::Text::new("a\u{7f}\té");
    assert_eq!(tab.clean_width(), Some(4));
    assert_eq!(tab.advance_column(0), 4);
}

fn literal_text_continuation(text: &'static str) -> String {
    flat_width_document(8, |writer| {
        writer.text("pre");
        writer.literal_text(text);
        writer.group(false, |writer| {
            writer.line();
            writer.text("next");
        });
    })
}

#[test]
fn text_width_across_blocks() {
    use super::text::Text;

    for len in 0..=33 {
        let ascii = "x".repeat(len);
        assert_eq!(Text::new(&ascii).clean_ascii_width(), Some(len));

        for offset in 0..=len {
            let (head, tail) = ascii.split_at(offset);

            let tab = format!("{head}\t{tail}");
            assert_eq!(Text::new(&tab).clean_ascii_width(), Some(len + 1));

            let control = format!("{head}\x0c{tail}");
            assert_eq!(Text::new(&control).clean_ascii_width(), Some(len + 1));

            let line = format!("{tab}\r\n{tail}");
            let first = Text::first_line(&line);
            assert_eq!(first.source(), tab);
            assert_eq!(first.clean_ascii_width(), Some(len + 1));

            let line = format!("{head}\n{tail}");
            assert_eq!(Text::new(&line).clean_width(), None);
            let first = Text::first_line(&line);
            assert_eq!(first.source(), head);
            assert_eq!(first.clean_ascii_width(), Some(offset));

            let unicode = format!("{head}界{tail}");
            assert_eq!(Text::new(&unicode).clean_width(), Some(len + 2));

            let line = format!("{unicode}\r\n{tail}");
            let first = Text::first_line(&line);
            assert_eq!(first.source(), unicode);
            assert_eq!(first.clean_width(), Some(len + 2));
        }
    }
}

#[test]
fn text_line_measurement() {
    let ascii = super::text::Text::new("ASCII");
    assert_eq!(ascii.advance_column(3), 8);

    let unicode = super::text::Text::new("世界");
    assert_eq!(unicode.advance_column(3), 7);

    let controls = super::text::Text::new("a\u{7f}\té");
    assert_eq!(controls.advance_column(3), 7);

    let tab = super::text::Text::new("a\tb");
    assert_eq!(tab.advance_column(0), 3);
    assert_eq!(tab.advance_column(3), 6);

    let separators = super::text::Text::new("a\u{2028}b\u{2029}c");
    assert_eq!(separators.advance_column(3), 8);

    assert_eq!(
        literal_text_continuation("é\r\n\u{7f}b"),
        "preé\n\u{7f}b next"
    );

    assert_eq!(
        literal_text_continuation("head\rtail"),
        "prehead\ntail\nnext"
    );

    assert_eq!(
        literal_text_continuation("head\n\t世界"),
        "prehead\n\t世界\nnext"
    );

    assert_eq!(
        literal_text_continuation("head\r\ntail\n"),
        "prehead\ntail\n next"
    );
}

#[test]
fn ordinary_text_lines() {
    let allocator = Allocator::new();
    let wide = PrintOptions::default();
    let narrow = PrintOptions {
        line_width: 5,
        ..wide
    };

    let doc = text_layout_document(&allocator, |writer| writer.text("a\nb"));
    assert_eq!(doc.print(wide), "a\nb cF");

    let doc = text_layout_document(&allocator, |writer| writer.text("a\nb"));
    assert_eq!(doc.print(narrow), "a\nb\ncB");

    let doc = text_layout_document(&allocator, |writer| writer.literal_text("a\nb"));
    assert_eq!(doc.print(wide), "a\nb\ncB");

    let mut writer = Writer::new(&allocator);
    writer.text("aa\n");
    writer.group(false, |writer| {
        writer.text("bb");
        writer.line();
        writer.text("cc");
    });
    let doc = writer.finish();
    assert_eq!(doc.print(narrow), "aa\nbb\ncc");

    let mut writer = Writer::new(&allocator);
    writer.text("a");
    writer.line_suffix(|writer| writer.text("!"));
    writer.text("x\ny");
    writer.hard_line();
    writer.text("z");
    let output = writer.finish().print(wide);
    assert_eq!(output, "ax\ny!\nz");

    let mut writer = Writer::new(&allocator);
    let text = record(&mut writer, |writer| writer.text("a\nb"));
    assert!(text.has_intrinsic_lines());
    assert!(!text.can_break());
    assert!(text.has_line_breaks());
    assert!(!text.preferred_breaks());
    assert!(text.try_flat().is_none());
    assert!(text.try_neutral().is_none());
    assert_eq!(super::text::Text::new("a\nb").clean_width(), None);
}

#[test]
fn text_line_endings() {
    let allocator = Allocator::new();
    let lf = PrintOptions::default();
    let crlf = PrintOptions {
        line_ending: LineEnding::CrLf,
        ..lf
    };
    let cr = PrintOptions {
        line_ending: LineEnding::Cr,
        ..lf
    };

    let doc = indented_text_document(&allocator, "a \n\tb\r\nc\rd\n");
    assert_eq!(doc.print(lf), "\n  a \n\tb\r\nc\rd\nend");

    let doc = indented_text_document(&allocator, "a \n\tb\r\nc\rd\n");
    assert_eq!(doc.print(crlf), "\r\n  a \r\n\tb\r\r\nc\rd\r\nend");

    let doc = indented_text_document(&allocator, "a \n\tb\r\nc\rd\n");
    assert_eq!(doc.print(cr), "\r  a \r\tb\r\rc\rd\rend");

    let doc = text_layout_document(&allocator, |writer| writer.literal_text("a\r\nb\rc"));
    assert_eq!(doc.print(lf), "a\nb\nc\ncB");

    let doc = text_layout_document(&allocator, |writer| writer.literal_text("a\r\nb\rc"));
    assert_eq!(doc.print(crlf), "a\r\nb\r\nc\r\ncB");

    let doc = text_layout_document(&allocator, |writer| writer.literal_text("a\r\nb\rc"));
    assert_eq!(doc.print(cr), "a\rb\rc\rcB");
}

fn recorded_fill_document(width: u16, inherited: bool, nested: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let inner = nested.then(|| {
        let (group, ()) = writer
            .record_group_with_value(|writer| {
                writer.fill(|writer| {
                    writer.fill_entry(|writer| writer.text("aa"));
                    writer.fill_entry(Writer::line);
                    writer.fill_entry(|writer| writer.text("bb"));
                });
                Ok::<_, std::convert::Infallible>(())
            })
            .unwrap();
        group.contents()
    });
    let (group, ()) = writer
        .record_group_with_value(|writer| {
            writer.fill(|writer| {
                writer.fill_entry(|writer| match inner {
                    Some(fragment) => writer.write_fragment(fragment),
                    None => writer.text("aa"),
                });
                if inner.is_none() {
                    writer.fill_entry(Writer::line);
                    writer.fill_entry(|writer| writer.text("bb"));
                }
                writer.fill_entry(Writer::line);
                writer.fill_entry(|writer| writer.text("cc"));
            });
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap();
    let fragment = if inherited {
        group.contents()
    } else {
        group.grouped()
    };
    let relocated = record(&mut writer, |writer| {
        writer.text("p:");
        writer.hard_line();
        writer.write_fragment(fragment);
    });
    writer.group(true, |writer| writer.write_fragment(relocated));
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

#[test]
fn fill_layout() {
    assert_eq!(
        fill_document(&["1", "2", "3", "4", "5", "6"], 20),
        "[1, 2, 3, 4, 5, 6];"
    );

    assert_eq!(
        fill_document(&["1", "2", "3", "4", "5", "6"], 10),
        "[\n  1, 2, 3,\n  4, 5, 6,\n];"
    );

    assert_eq!(
        fill_document(&["1", "2", "3", "4", "5", "6"], 8),
        "[\n  1, 2,\n  3, 4,\n  5, 6,\n];"
    );

    assert_eq!(
        fill_document(&["long_element", "2", "3"], 10),
        "[\n  long_element,\n  2, 3,\n];"
    );

    assert_eq!(grouped_fill_document(20), "[[a b], x, y];");

    assert_eq!(grouped_fill_document(10), "[\n  [a b],\n  x, y,\n];");

    assert_eq!(grouped_fill_document(7), "[\n  [a\n  b],\n  x, y,\n];");

    assert_eq!(recorded_fill_document(5, false, false), "p:\naa bb\ncc");

    assert_eq!(recorded_fill_document(5, true, false), "p:\naa bb\ncc");

    assert_eq!(recorded_fill_document(80, false, false), "p:\naa bb cc");

    assert_eq!(recorded_fill_document(80, true, false), "p:\naa bb cc");

    assert_eq!(recorded_fill_document(5, false, true), "p:\naa bb\ncc");

    assert_eq!(recorded_fill_document(5, true, true), "p:\naa bb\ncc");

    assert_eq!(recorded_fill_document(80, false, true), "p:\naa bb cc");

    assert_eq!(recorded_fill_document(80, true, true), "p:\naa bb cc");
}

fn fill_entry_document(width: u16, write: impl FnOnce(&mut Writer<'_>)) -> String {
    flat_width_document(width, |writer| writer.fill(write))
}

#[test]
fn fill_separator_layouts() {
    let words = |width| {
        fill_entry_document(width, |writer| {
            writer.fill_entry(|writer| writer.text("界"));
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| writer.text("e\u{301}"));
            writer.fill_entry(Writer::soft_line);
            writer.fill_entry(|writer| writer.text("yz"));
        })
    };
    assert_eq!(words(6), "界 e\u{301}yz");

    assert_eq!(words(4), "界 e\u{301}\nyz");

    assert_eq!(words(3), "界\ne\u{301}yz");

    let separator_lines = fill_entry_document(5, |writer| {
        writer.fill_entry(|writer| writer.text("a"));
        writer.fill_entry(|writer| {
            writer.line();
            writer.line();
        });
        writer.fill_entry(|writer| writer.text("b"));
        writer.fill_entry(Writer::line);
        writer.fill_entry(|writer| writer.text("c"));
    });
    assert_eq!(separator_lines, "a  b\nc");

    let trailing_line = fill_entry_document(5, |writer| {
        writer.fill_entry(|writer| {
            writer.text("a");
            writer.line();
        });
        writer.fill_entry(Writer::line);
        writer.fill_entry(|writer| writer.text("b"));
        writer.fill_entry(Writer::line);
        writer.fill_entry(|writer| writer.text("c"));
    });
    assert_eq!(trailing_line, "a  b\nc");

    let empty_item = fill_entry_document(1, |writer| {
        writer.fill_entry(|writer| writer.text("a"));
        writer.fill_entry(Writer::line);
        writer.fill_entry(|_| {});
        writer.fill_entry(Writer::soft_line);
        writer.fill_entry(|_| {});
    });
    assert_eq!(empty_item, "a\n");

    let summarized_separator = fill_entry_document(5, |writer| {
        writer.fill_entry(|writer| writer.text("a"));
        writer.fill_entry(|writer| {
            writer.group(false, |writer| {
                writer.line();
                writer.line();
            });
        });
        writer.fill_entry(|writer| writer.text("b"));
        writer.fill_entry(Writer::line);
        writer.fill_entry(|writer| writer.text("c"));
    });
    assert_eq!(summarized_separator, "a  b\nc");
}

#[test]
fn fill_trailing_separator() {
    let allocator = Allocator::new();
    let document = |pairs| {
        doc(&allocator, |writer| {
            writer.group(false, |writer| {
                writer.indent(|writer| {
                    writer.fill(|writer| {
                        for _ in 0..pairs {
                            writer.fill_entry(|writer| writer.text("aaa"));
                            writer.fill_entry(|writer| {
                                writer.text(",");
                                writer.line();
                            });
                        }
                    });
                });
            });
        })
    };
    let options = |line_width| PrintOptions {
        line_width,
        ..PrintOptions::default()
    };
    let print = |width, pairs| document(pairs).print(options(width));
    assert_eq!(print(2, 1), "aaa,\n  ");

    assert_eq!(print(3, 1), "aaa, ");

    assert_eq!(print(4, 1), "aaa, ");

    assert_eq!(print(5, 2), "aaa,\n  aaa, ");

    assert_eq!(print(8, 2), "aaa, aaa, ");

    let retained = document(2).clean();
    let bytes = Doc { ..retained }.encode();
    assert_eq!(retained.print(options(8)), "aaa, aaa, ");
    let decoded = Doc::decode(&allocator, &bytes).unwrap();
    assert_eq!(decoded.print(options(8)), "aaa, aaa, ");

    let literal = fill_entry_document(2, |writer| {
        writer.fill_entry(|writer| {
            writer.text("a ");
            writer.literal_line_without_break_parent();
            writer.if_flat("F");
            writer.if_break("B");
        });
        writer.fill_entry(Writer::line);
    });
    assert_eq!(literal, "a \nF ");

    let suffix = fill_entry_document(4, |writer| {
        writer.fill_entry(|writer| {
            writer.text("a");
            writer.line_suffix(|writer| writer.text("!"));
        });
        writer.fill_entry(|writer| {
            writer.if_flat("F");
            writer.if_break("B");
            writer.line_suffix_boundary();
        });
    });
    assert_eq!(suffix, "aF!\n");
}

#[test]
fn flat_scopes() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.text("before");
        writer.line();
        write_flat(writer, |writer| {
            writer.group(true, |writer| write_pair(writer, "first", "second"));
        });
        writer.line();
        writer.text("after");
    });
    assert_eq!(
        writer.finish().print(PrintOptions {
            line_width: 5,
            ..PrintOptions::default()
        }),
        "before\n[first, second]\nafter"
    );

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let fragment = record(&mut writer, |writer| {
        writer.group(false, |writer| {
            writer.text("first");
            writer.hard_line();
            writer.text("second");
        });
    });
    assert!(fragment.try_flat().is_none());
    writer.write_fragment(fragment);
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "first\nsecond"
    );

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let fragment = record(&mut writer, |writer| {
        writer.group(false, |writer| {
            writer.text("first");
            writer.line_suffix(|writer| write_comment_suffix(writer, "// comment"));
            writer.line();
            writer.text("second");
        });
    });
    assert!(fragment.try_flat().is_none());
    writer.write_fragment(fragment);
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "first // comment\nsecond"
    );

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| {
                write_flat(writer, |writer| write_pair(writer, "first", "second"));
            });
            writer.fill_entry(|writer| writer.line());
            writer.fill_entry(|writer| writer.text("last"));
        });
    });
    assert_eq!(
        writer.finish().print(PrintOptions {
            line_width: 5,
            ..PrintOptions::default()
        }),
        "[first, second]\nlast"
    );
}

fn current_mode_fill(width: u16, expand_next: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let group = writer.next_group_id();
    writer.group_with_id(GroupRequest::Expanded, Some(group), |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| writer.text("aa"));
            writer.fill_entry(|writer| {
                writer.if_break_for(ConditionTarget::Group(group), ",");
                writer.if_flat_for(ConditionTarget::Group(group), "unused");
                writer.if_break("!");
                writer.if_flat(" ");
                writer.soft_line();
            });
            writer.fill_entry(|writer| writer.group(expand_next, |writer| writer.text("bb")));
        });
    });
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn current_mode_group(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.if_break("B");
        writer.if_flat("1234");
        writer.line();
        writer.text("x");
    });
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

#[test]
fn current_mode_scopes() {
    assert_eq!(current_mode_fill(8, false), "aa, bb");

    assert_eq!(current_mode_fill(5, false), "aa,!\nbb");

    assert_eq!(current_mode_fill(8, true), "aa,!\nbb");

    assert_eq!(current_mode_group(6), "1234 x");

    assert_eq!(current_mode_group(5), "B\nx");
}

fn conditional_document(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let broken = record(&mut writer, |writer| {
        writer.indent(|writer| {
            writer.line();
            writer.text("b");
        });
        writer.line();
        writer.text("c");
    });
    let flat = record(&mut writer, |writer| {
        writer.text(" ");
        writer.group(false, |writer| {
            writer.text("d");
            writer.line();
            writer.text("e");
        });
    });
    writer.group(false, |writer| {
        writer.text("a");
        writer.if_break_doc(ConditionTarget::Current, broken, flat);
    });
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn named_condition_document(printed: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let group = writer.next_group_id();
    let named = record(&mut writer, |writer| {
        writer.group_with_id(GroupRequest::Auto, Some(group), |writer| {
            writer.text("a");
            writer.line();
            writer.text("b");
        });
    });
    if printed {
        writer.text("xxxx");
        writer.write_fragment(named);
        writer.hard_line();
    }
    writer.group(false, |writer| {
        writer.write_fragment(named);
        writer.line();
        writer.if_break_for(ConditionTarget::Group(group), "!");
        writer.if_flat_for(ConditionTarget::Group(group), "long");
    });
    writer.finish().print(PrintOptions {
        line_width: 5,
        ..PrintOptions::default()
    })
}

#[test]
fn conditional_documents() {
    assert_eq!(conditional_document(20), "a d e");

    assert_eq!(conditional_document(4), "a\n  b\nc");

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let broken = record(&mut writer, |writer| writer.text("B"));
    let flat = record(&mut writer, |writer| {
        writer.hard_line();
        writer.text("flat");
    });
    writer.group(false, |writer| {
        writer.text("a");
        writer.if_break_doc(ConditionTarget::Current, broken, flat);
        writer.text("b");
    });
    assert_eq!(writer.finish().print(PrintOptions::default()), "aBb");

    let mut writer = Writer::new(&allocator);
    let empty = record(&mut writer, |_| {});
    writer.group(false, |writer| {
        writer.text("a");
        writer.if_break_doc(ConditionTarget::Current, empty, empty);
        writer.line();
        writer.text("b");
    });
    let narrow = PrintOptions {
        line_width: 3,
        ..PrintOptions::default()
    };
    assert_eq!(writer.finish().print(narrow), "a b");
}

#[test]
fn named_condition_measurement() {
    assert_eq!(named_condition_document(false), "a b\nlong");

    // A repeated group still has its previously printed mode during probing.
    // Printing the accepted flat candidate then updates that binding.
    assert_eq!(named_condition_document(true), "xxxxa\nb\na b long");
}

fn named_indent_projection(printed: bool) -> String {
    flat_width_document(80, |writer| {
        let group = writer.next_group_id();
        if printed {
            writer.group_with_id(GroupRequest::Expanded, Some(group), |writer| {
                writer.text("g");
            });
        }
        let write = |writer: &mut Writer<'_>| {
            writer.text("a");
            writer.indent_if_break(group, |writer| {
                writer.line();
                writer.text("F");
            });
            writer.text("b");
        };
        write_flat(writer, write);
        writer.hard_line();
        writer.text("z");
    })
}

fn named_indent_suffix_projection(binding: Option<bool>, nested: bool) -> String {
    flat_width_document(80, |writer| {
        let group = writer.next_group_id();
        if let Some(expand) = binding {
            writer.group_with_id(expand.into(), Some(group), |writer| writer.text("g"));
            writer.literal_line();
        }
        writer.text("a");
        writer.line_suffix(|writer| writer.text("S"));
        let write = |writer: &mut Writer<'_>| {
            writer.indent_if_break(group, |writer| {
                let body = |writer: &mut Writer<'_>| {
                    writer.line_suffix_boundary();
                    writer.text("x");
                };
                if nested {
                    writer.indent_if_break(group, body);
                } else {
                    body(writer);
                }
            });
        };
        write_flat(writer, write);
        writer.hard_line();
        writer.text("z");
    })
}

#[test]
fn named_indent_suffix_bindings() {
    assert_eq!(named_indent_suffix_projection(None, false), "aS\nz");

    assert_eq!(
        named_indent_suffix_projection(Some(false), false),
        "g\naS\nx\nz"
    );

    assert_eq!(
        named_indent_suffix_projection(Some(true), false),
        "g\naS\n  x\nz"
    );

    assert_eq!(
        named_indent_suffix_projection(Some(true), true),
        "g\naS\n    x\nz"
    );
}

#[test]
fn named_condition_bindings() {
    let unprinted = flat_width_document(80, |writer| {
        let group = writer.next_group_id();
        writer.text("a");
        writer.if_break_for(ConditionTarget::Group(group), "B");
        writer.if_flat_for(ConditionTarget::Group(group), "F");
        writer.text("b");
    });
    assert_eq!(unprinted, "ab");

    let unprinted_indent = flat_width_document(80, |writer| {
        let group = writer.next_group_id();
        writer.text("a");
        writer.indent_if_break(group, |writer| writer.text("F"));
        writer.text("b");
    });
    assert_eq!(unprinted_indent, "ab");

    let retained_definition = flat_width_document(80, |writer| {
        let group = writer.next_group_id();
        let definition = record(writer, |writer| {
            writer.group_with_id(GroupRequest::Expanded, Some(group), |writer| {
                writer.text("a")
            });
        });
        assert!(definition.try_flat().is_none());
        writer.write_fragment(definition);
        writer.if_break_for(ConditionTarget::Group(group), "B");
        writer.if_flat_for(ConditionTarget::Group(group), "F");
    });
    assert_eq!(retained_definition, "aB");

    let fill_binding = flat_width_document(80, |writer| {
        let group = writer.next_group_id();
        let definition = record(writer, |writer| {
            writer.group_with_id(GroupRequest::Expanded, Some(group), |_| {});
        });
        assert!(definition.try_flat().is_none());
        writer.write_fragment(definition);
        let retained = record(writer, |writer| writer.write_fragment(definition));
        assert!(retained.try_flat().is_none());
        let empty = record(writer, |_| {});
        writer.group(true, |writer| {
            writer.fill(|writer| {
                writer.fill_entry(|writer| {
                    writer.if_break_doc(ConditionTarget::Current, empty, retained);
                });
            });
        });
        writer.if_break_for(ConditionTarget::Group(group), "B");
        writer.if_flat_for(ConditionTarget::Group(group), "F");
    });
    assert_eq!(fill_binding, "B");

    assert_eq!(named_indent_projection(false), "ab\nz");

    assert_eq!(named_indent_projection(true), "ga Fb\nz");
}

fn write_flat<'a>(writer: &mut Writer<'a>, write: impl FnOnce(&mut Writer<'a>)) {
    let fragment = record(writer, write);
    writer.write_flat_fragment(fragment.try_flat().unwrap());
}

fn record<'a>(writer: &mut Writer<'a>, write: impl FnOnce(&mut Writer<'a>)) -> super::Fragment<'a> {
    writer
        .record_with_value(|writer| {
            write(writer);
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap()
        .0
}

#[test]
fn recording_scopes() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let result = writer.record_with_value(|outer| {
        let inner = record(outer, |w| {
            w.named_group(true, |w| w.hard_line());
            w.label(LabelId(0), |w| w.text("discard"));
        });
        outer.write_fragment(inner);
        Err::<(), _>(())
    });
    assert!(result.is_err());

    let value = record(&mut writer, |outer| {
        let inner = record(outer, |w| w.text("value"));
        outer.write_fragment(inner);
    });
    assert!(value.try_neutral().is_some());
    assert!(!value.has_labels());
    assert!(!value.has_intrinsic_lines());

    writer.write_fragment(value);
    let doc = writer.finish();
    assert_eq!(doc.group_count, 0);
    assert_eq!(doc.print(PrintOptions::default()), "value");
}

#[test]
fn text_queries() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("price$");
    writer.soft_line();
    writer.group(false, |w| w.if_flat("{amount}"));
    let doc = writer.finish();
    assert!(doc.may_join_text(b'$', b'{'));
    assert!(!doc.may_join_text(b'{', b'$'));

    let mut writer = Writer::new(&allocator);
    writer.text("$");
    writer.hard_line();
    writer.text("{amount}");
    assert!(!writer.finish().may_join_text(b'$', b'{'));

    let mut writer = Writer::new(&allocator);
    let markers = record(&mut writer, |writer| writer.text("~~"));
    writer.write_fragment(markers);
    writer.soft_line();
    writer.write_fragment(markers);
    writer.line();
    writer.write_fragment(markers);
    let doc = writer.finish();
    assert_eq!(doc.max_text_run(b'~'), 4);
    assert_eq!(doc.max_text_run(b'-'), 0);

    let mut writer = Writer::new(&allocator);
    let isolated = record(&mut writer, |writer| {
        writer.text("α");
        writer.group(false, |writer| writer.if_break("~~"));
        writer.text("β");
    });
    writer.write_fragment(isolated);
    writer.write_fragment(isolated);
    let doc = writer.finish();
    assert_eq!(doc.max_text_run(b'~'), 2);

    let mut writer = Writer::new(&allocator);
    let unbound = writer.next_group_id();
    writer.text("a~");
    writer.indent_if_break(unbound, |writer| writer.text("x"));
    writer.text("~b");
    let doc = writer.finish();
    assert_eq!(doc.max_text_run(b'~'), 2);

    let mut writer = Writer::new(&allocator);
    let unbound = writer.next_group_id();
    let a = record(&mut writer, |writer| writer.text("a"));
    let b = record(&mut writer, |writer| writer.text("b"));
    writer.text("~~ ");
    writer.trim();
    writer.if_break_doc(ConditionTarget::Group(unbound), a, b);
    writer.text("~");
    writer.line_suffix(|writer| writer.text("~~"));
    let doc = writer.finish();
    assert_eq!(doc.max_text_run(b'~'), 5);

    let mut writer = Writer::new(&allocator);
    let visible = record(&mut writer, |writer| writer.text("value"));
    let stored = record(&mut writer, Writer::trim);
    writer.text("~~ ");
    writer.write_group_with_states(GroupRequest::Auto, None, visible, stored, &[visible]);
    writer.text("~");
    let doc = writer.finish();
    assert_eq!(doc.max_text_run(b'~'), 3);

    let mut writer = Writer::new(&allocator);
    writer.align_text("~~ \t", |w| {
        w.hard_line();
        w.trim();
        w.text("~");
    });
    let doc = writer.finish();
    assert_eq!(doc.max_text_run(b'~'), 3);
    assert_eq!(doc.print(PrintOptions::default()), "\n~~~");

    let mut writer = Writer::new(&allocator);
    writer.text("value");
    let doc = writer.finish();
    assert!(doc.any_text(|s| s == "value"));
    assert!(!doc.any_text(|s| s.contains('"')));

    let mut writer = Writer::new(&allocator);
    let primary = record(&mut writer, |writer| writer.text("primary"));
    let fallback = record(&mut writer, |writer| {
        writer.if_break("broken");
        writer.if_flat("flat");
    });
    writer.write_group_with_states(GroupRequest::Auto, None, primary, fallback, &[]);
    let doc = writer.finish();
    assert!(doc.any_text(|s| s == "primary"));
    assert!(doc.any_text(|s| s == "broken"));
    assert!(doc.any_text(|s| s == "flat"));
    assert!(!doc.any_text(|s| s == "missing"));

    let mut writer = Writer::new(&allocator);
    let broken = record(&mut writer, |w| w.text("broken"));
    let flat = record(&mut writer, |w| w.text("flat"));
    let choice = record(&mut writer, |w| {
        w.if_break_doc(ConditionTarget::Current, broken, flat)
    });
    let last = record(&mut writer, |w| w.text("last"));
    writer.write_alternatives(&[choice], last);
    let doc = writer.finish();
    assert!(doc.any_text(|s| s == "broken"));
    assert!(doc.any_text(|s| s == "flat"));
    assert!(doc.any_text(|s| s == "last"));
    assert!(!doc.any_text(|s| s == "missing"));

    let mut writer = Writer::new(&allocator);
    let shared = record(&mut writer, |w| w.line_suffix(|w| w.text("// suffix")));
    writer.align_text("> ", |w| w.write_fragment(shared));
    writer.write_fragment(shared);
    let doc = writer.finish();
    assert!(doc.any_text(|s| s.starts_with('>')));
    assert!(doc.any_text(|s| s.contains("suffix")));
}

#[test]
fn fragment_line_breaks() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let atom = record(&mut writer, |writer| {
        writer.group(false, |writer| writer.text("value"))
    });
    assert!(!atom.can_break());

    let soft = record(&mut writer, Writer::soft_line);
    assert!(soft.can_break());

    let flat = record(&mut writer, |writer| {
        writer.write_flat_fragment(soft.try_flat().unwrap())
    });
    assert!(!flat.can_break());

    let nested = record(&mut writer, |writer| writer.write_fragment(soft));
    assert!(nested.can_break());

    let group = writer.named_group(false, |writer| writer.text("head"));
    let conditional = record(&mut writer, |writer| writer.soft_line_if_break(group));
    assert!(conditional.can_break());

    let named = record(&mut writer, |writer| {
        writer.if_break_doc(ConditionTarget::Group(group), soft, soft);
    });
    assert!(named.can_break());

    let flat_named = record(&mut writer, |writer| {
        writer.write_flat_fragment(named.try_flat().unwrap());
    });
    assert!(!flat_named.can_break());

    let hard = record(&mut writer, Writer::hard_line);
    assert!(hard.can_break());

    let literal = record(&mut writer, Writer::literal_line);
    assert!(literal.can_break());

    let current = record(&mut writer, |writer| {
        writer.if_break_doc(ConditionTarget::Current, soft, atom);
    });
    assert!(current.can_break());

    let flat_current = record(&mut writer, |writer| {
        writer.write_flat_fragment(current.try_flat().unwrap())
    });
    assert!(!flat_current.can_break());

    let multiline = record(&mut writer, |writer| writer.literal_text("first\nlast"));
    assert!(multiline.can_break());

    let fallback_only = record(&mut writer, |writer| {
        writer.write_alternatives(&[atom], hard)
    });
    assert!(!fallback_only.can_break());

    let first = record(&mut writer, |writer| {
        writer.write_alternatives(&[soft], atom)
    });
    assert!(first.can_break());
}

#[test]
fn fragment_capabilities() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let atom = record(&mut writer, |writer| {
        writer.group(false, |writer| {
            writer.text("宽\tvalue");
            writer.space();
            writer.text("tail");
        });
    });
    assert!(atom.try_neutral().is_some());
    assert!(atom.try_flat().is_some());
    assert!(!atom.has_intrinsic_lines());

    let nested = record(&mut writer, |writer| {
        writer.write_fragment(atom);
        writer.write_flat_fragment(atom.try_flat().unwrap());
    });
    assert!(nested.try_neutral().is_some());

    let conditional = record(&mut writer, |writer| {
        writer.text("value");
        writer.if_break(",");
        writer.if_flat(".");
    });
    assert!(conditional.try_neutral().is_none());
    assert!(conditional.try_flat().is_some());
    assert!(!conditional.has_intrinsic_lines());

    let flat_conditional = record(&mut writer, |writer| {
        writer.write_flat_fragment(conditional.try_flat().unwrap());
    });
    assert!(flat_conditional.try_neutral().is_none());
    assert!(flat_conditional.try_flat().is_some());

    let current = record(&mut writer, write_current_mode_lines);
    assert!(current.try_neutral().is_none());
    assert!(current.try_flat().is_some());
    assert!(!current.has_intrinsic_lines());

    let projected = record(&mut writer, |writer| {
        writer.write_flat_fragment(current.try_flat().unwrap());
    });
    assert!(projected.try_neutral().is_none());
    assert!(projected.try_flat().is_some());
    assert!(!projected.has_intrinsic_lines());
    writer.write_flat_fragment(projected.try_flat().unwrap());

    let empty = record(&mut writer, |_| {});
    let multiline = record(&mut writer, |writer| writer.literal_text("first\nlast"));
    let multiline_current = record(&mut writer, |writer| {
        writer.if_break_doc(ConditionTarget::Current, empty, multiline);
    });
    assert!(multiline_current.try_neutral().is_none());
    assert!(multiline_current.try_flat().is_none());

    let named = record(&mut writer, |writer| {
        writer.named_group(false, |writer| {
            writer.text("value");
            writer.soft_line();
        });
    });
    assert!(named.try_neutral().is_none());
    assert!(named.try_flat().is_none());
    assert!(!named.has_intrinsic_lines());

    let id = writer.next_group_id();
    let named_fragment = writer.group_fragment_with_id(GroupRequest::Auto, Some(id), atom);
    assert!(named_fragment.try_neutral().is_none());
    assert!(named_fragment.try_flat().is_none());

    let expanded = record(&mut writer, |writer| {
        writer.group(true, |writer| writer.text("value"));
    });
    assert!(expanded.try_neutral().is_none());
    assert!(expanded.try_flat().is_some());
    assert!(!expanded.has_intrinsic_lines());

    let propagation = record(&mut writer, Writer::break_parent);
    assert!(propagation.try_flat().is_none());
    assert!(!propagation.has_intrinsic_lines());

    let mandatory = record(&mut writer, |writer| {
        writer.text("first");
        writer.hard_line();
        writer.text("last");
    });
    assert!(mandatory.try_neutral().is_none());
    assert!(mandatory.try_flat().is_none());
    assert!(mandatory.has_intrinsic_lines());

    let suffix = record(&mut writer, |writer| {
        writer.line_suffix(|writer| writer.text("// tail"));
    });
    assert!(suffix.has_intrinsic_lines());

    let broken_lines = record(&mut writer, |writer| {
        writer.if_break_doc(ConditionTarget::Current, mandatory, atom);
    });
    assert!(broken_lines.has_intrinsic_lines());

    let flat_lines = record(&mut writer, |writer| {
        writer.if_break_doc(ConditionTarget::Current, atom, mandatory);
    });
    assert!(flat_lines.has_intrinsic_lines());

    let separators = record(&mut writer, |writer| writer.text("first\u{2028}last"));
    assert!(separators.try_neutral().is_some());
    assert!(separators.try_flat().is_some());

    let choices = record(&mut writer, |writer| {
        writer.write_alternatives(&[atom], expanded);
    });
    assert!(choices.try_neutral().is_none());
    assert!(choices.try_flat().is_some());

    let flattened = record(&mut writer, |writer| {
        write_flat(writer, |writer| {
            writer.group(true, |writer| {
                writer.text("value");
                writer.if_break(",");
                writer.if_flat(".");
                write_current_mode_lines(writer);
            });
        });
    });
    assert!(flattened.try_flat().is_some());
    let mut flattened_writer = Writer::new(&allocator);
    flattened_writer.write_fragment(flattened);
    let output = flattened_writer.finish().print(PrintOptions::default());
    assert_eq!(output, "value.flat");

    let grouped = writer.group_fragment(false, atom);
    assert!(grouped.try_neutral().is_some());
    assert!(!grouped.preferred_breaks());

    let forced = writer.group_fragment(true, atom);
    assert!(forced.try_neutral().is_none());
    assert!(forced.try_flat().is_some());
    assert!(forced.preferred_breaks());

    let required = writer.group_fragment(false, mandatory);
    assert!(required.try_flat().is_none());
    assert!(required.preferred_breaks());
}

fn write_current_mode_lines(writer: &mut Writer<'_>) {
    let broken = record(writer, |writer| {
        writer.text("broken");
        writer.line();
        writer.text("branch");
    });
    let flat = record(writer, |writer| writer.text("flat"));
    writer.if_break_doc(ConditionTarget::Current, broken, flat);
}

#[test]
fn current_mode_flat_projection() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let conditional = record(&mut writer, write_current_mode_lines);
    writer.write_flat_fragment(conditional.try_flat().unwrap());
    assert_eq!(writer.finish().print(PrintOptions::default()), "flat");
}

fn recorded_group_document(write: impl FnOnce(&mut Writer<'_>), inherited: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let (group, ()) = writer
        .record_group_with_value(|writer| {
            write(writer);
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap();
    writer.group(true, |writer| {
        let fragment = if inherited {
            group.contents()
        } else {
            group.grouped()
        };
        writer.write_fragment(fragment);
    });
    writer.finish().print(PrintOptions::default())
}

fn completed_group_document(write: impl FnOnce(&mut Writer<'_>), expand: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let content = record(&mut writer, write);
    let group = writer.group_fragment(expand, content);
    writer.group(true, |writer| writer.write_fragment(group));
    writer.finish().print(PrintOptions::default())
}

fn write_group_lines(writer: &mut Writer<'_>) {
    writer.text("first");
    writer.line();
    writer.if_flat("flat");
    writer.if_break("broken");
}

#[test]
fn recorded_group_layouts() {
    assert_eq!(
        recorded_group_document(write_group_lines, false),
        "first flat"
    );

    assert_eq!(
        recorded_group_document(write_group_lines, true),
        "first\nbroken"
    );

    assert_eq!(
        completed_group_document(write_group_lines, false),
        "first flat"
    );

    assert_eq!(
        completed_group_document(write_group_lines, true),
        "first\nbroken"
    );
}

fn record_choice<'a>(writer: &mut Writer<'a>, write: impl FnOnce(&mut Writer<'a>)) -> Fragment<'a> {
    writer
        .record_with_value(|writer| {
            write(writer);
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap()
        .0
}

fn selected_choice_document(
    options: PrintOptions,
    expand: bool,
    write: impl FnOnce(&mut Writer<'_>),
) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let compact = record_choice(&mut writer, write);
    let expanded = record_choice(&mut writer, |writer| {
        writer.text("f");
        writer.if_break("!");
    });
    writer.group(expand, |writer| {
        writer.write_alternatives(&[compact], expanded);
        writer.if_break("?");
        writer.if_flat(".");
    });
    writer.finish().print(options)
}

fn write_selected_choice_lines(writer: &mut Writer<'_>) {
    writer.text("a");
    writer.line();
    writer.text("b");
    writer.if_break(",");
}

fn write_selected_choice_nested(writer: &mut Writer<'_>) {
    let nested = record(writer, |writer| {
        writer.text("long");
        let group = writer.named_group(true, |writer| {
            writer.text("(");
            writer.hard_line();
            writer.text("inner");
            writer.if_break("!");
            writer.hard_line();
            writer.text(")");
        });
        writer.indent_if_break(group, |writer| {
            writer.hard_line();
            writer.text("named");
        });
    });
    let expanded = record(writer, |writer| {
        writer.text("other");
        writer.hard_line();
        writer.text("rest");
    });
    writer.text("a");
    writer.line();
    writer.write_alternatives(&[nested], expanded);
    writer.if_flat(".");
}

fn write_selected_choice_suffix(writer: &mut Writer<'_>) {
    writer.text("a");
    writer.line_suffix(|writer| {
        writer.if_flat(" flat");
        writer.if_break(" broken");
    });
    writer.group(true, |writer| {
        writer.hard_line();
        writer.text("b");
    });
}

fn selected_suffix_document() -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let compact = record_choice(&mut writer, |writer| {
        writer.text("a");
        writer.line_suffix(|writer| {
            writer.if_flat(" flat");
            writer.if_break(" broken");
        });
    });
    writer.group(true, |writer| {
        writer.write_alternatives(&[compact], compact);
        writer.hard_line();
        writer.text("b");
        writer.if_break("?");
    });
    writer.finish().print(PrintOptions::default())
}

#[test]
fn selected_layout_modes() {
    let wide = PrintOptions {
        line_width: 4,
        ..PrintOptions::default()
    };
    let narrow = PrintOptions {
        line_width: 3,
        ..wide
    };
    let nested = PrintOptions {
        line_width: 20,
        ..wide
    };

    let output = selected_choice_document(wide, false, write_selected_choice_lines);
    assert_eq!(output, "a b.");

    let output = selected_choice_document(wide, true, write_selected_choice_lines);
    assert_eq!(output, "a b?");

    let output = selected_choice_document(narrow, false, write_selected_choice_lines);
    assert_eq!(output, "f!?");

    let output = selected_choice_document(narrow, true, write_selected_choice_lines);
    assert_eq!(output, "f!?");

    let output = selected_choice_document(nested, true, write_selected_choice_nested);
    assert_eq!(output, "a long(\ninner!\n)\n  named.?");

    let output = selected_choice_document(wide, true, write_selected_choice_nested);
    assert_eq!(output, "f!?");

    let output = selected_choice_document(nested, true, write_selected_choice_suffix);
    assert_eq!(output, "a flat\nb?");

    let output = selected_suffix_document();
    assert_eq!(output, "a flat\nb?");
}

#[test]
fn selected_layout_capabilities() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let text = record_choice(&mut writer, |writer| writer.text("text"));
    assert!(text.try_neutral().is_some());

    let conditional = record_choice(&mut writer, write_selected_choice_lines);
    assert!(conditional.try_neutral().is_none());
    writer.group(true, |writer| {
        writer.write_flat_fragment(conditional.try_flat().unwrap());
    });
    assert_eq!(writer.finish().print(PrintOptions::default()), "a b");

    let mut writer = Writer::new(&allocator);
    let required = record_choice(&mut writer, Writer::hard_line);
    assert!(required.try_flat().is_none());
    assert!(required.preferred_breaks());
}

fn write_group_suffix(writer: &mut Writer<'_>) {
    writer.text("first");
    writer.line_suffix(|writer| write_comment_suffix(writer, "// trailing"));
    writer.soft_line();
    writer.text("last");
}

#[test]
fn recorded_group_boundaries() {
    assert_eq!(
        recorded_group_document(write_group_suffix, false),
        "first // trailing\nlast"
    );

    assert_eq!(
        recorded_group_document(write_group_suffix, true),
        "first // trailing\nlast"
    );

    assert_eq!(
        completed_group_document(write_group_suffix, false),
        "first // trailing\nlast"
    );
}

fn write_group_named_scope(writer: &mut Writer<'_>) {
    let group = writer.named_group(true, |writer| {
        writer.text("first");
        writer.line();
        writer.text("last");
    });
    writer.soft_line_if_break(group);
    writer.text("tail");
}

#[test]
fn recorded_group_named_scopes() {
    assert_eq!(
        recorded_group_document(write_group_named_scope, false),
        "first\nlast\ntail"
    );

    assert_eq!(
        recorded_group_document(write_group_named_scope, true),
        "first\nlast\ntail"
    );

    assert_eq!(
        completed_group_document(write_group_named_scope, false),
        "first\nlast\ntail"
    );
}

fn neutral_continuation(width: u16, neutral: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let fragment = record(&mut writer, |writer| {
        writer.group(false, |writer| writer.text("abc"));
    });
    writer.group(false, |writer| {
        if neutral {
            writer.write_neutral_fragment(fragment.try_neutral().unwrap());
        } else {
            writer.write_fragment(fragment);
        }
        writer.line();
        writer.if_flat("flat");
        writer.if_break("broken");
    });
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn neutral_named_scope(neutral: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let fragment = record(&mut writer, |writer| {
        writer.group(false, |writer| writer.text("宽\tz"));
    });
    let group = writer.named_group(true, |writer| {
        writer.text(">");
        if neutral {
            writer.write_neutral_fragment(fragment.try_neutral().unwrap());
        } else {
            writer.write_fragment(fragment);
        }
        writer.line();
        writer.if_flat("flat");
        writer.if_break("broken");
    });
    writer.soft_line_if_break(group);
    writer.text("after");
    writer.finish().print(PrintOptions::default())
}

fn neutral_fill(width: u16, neutral: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let fragment = record(&mut writer, |writer| {
        writer.group(false, |writer| writer.text("abc"));
    });
    writer.group(false, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| {
                if neutral {
                    writer.write_neutral_fragment(fragment.try_neutral().unwrap());
                } else {
                    writer.write_fragment(fragment);
                }
            });
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| writer.text("xy"));
        });
    });
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

#[test]
fn neutral_replay() {
    assert_eq!(neutral_continuation(8, false), "abc flat");
    assert_eq!(
        neutral_continuation(8, true),
        neutral_continuation(8, false)
    );

    assert_eq!(neutral_continuation(7, false), "abc\nbroken");
    assert_eq!(
        neutral_continuation(7, true),
        neutral_continuation(7, false)
    );

    assert_eq!(neutral_named_scope(false), ">宽\tz\nbroken\nafter");
    assert_eq!(neutral_named_scope(true), neutral_named_scope(false));

    assert_eq!(neutral_fill(6, false), "abc xy");
    assert_eq!(neutral_fill(6, true), neutral_fill(6, false));

    assert_eq!(neutral_fill(5, false), "abc\nxy");
    assert_eq!(neutral_fill(5, true), neutral_fill(5, false));
}

fn neutral_after_forced_line<'a>(
    allocator: &'a Allocator,
    neutral: bool,
    gap: impl FnOnce(&mut Writer<'a>),
) -> Doc<'a> {
    let mut writer = Writer::new(allocator);
    let fragment = record(&mut writer, gap);
    let replay = fragment.try_neutral().unwrap();
    writer.group(false, |writer| {
        writer.text("a");
        writer.hard_line_without_break_parent();
        if neutral {
            writer.write_neutral_fragment(replay);
        } else {
            writer.write_fragment(fragment);
        }
        writer.group(false, |writer| {
            writer.text("bbbb");
            writer.line();
            writer.text("cccc");
        });
    });
    writer.finish()
}

fn write_neutral_group(writer: &mut Writer<'_>) {
    writer.group(false, |writer| writer.text("x"));
}

#[test]
fn neutral_remeasurement() {
    let allocator = Allocator::new();
    let narrow = PrintOptions {
        line_width: 8,
        ..PrintOptions::default()
    };
    let wide = PrintOptions {
        line_width: 10,
        ..narrow
    };
    let flat = "a\nxbbbb cccc";
    let broken = "a\nxbbbb\ncccc";

    let normal = neutral_after_forced_line(&allocator, false, write_neutral_group);
    let neutral = neutral_after_forced_line(&allocator, true, write_neutral_group);
    for options in [narrow, wide] {
        assert_eq!(Doc { ..normal }.print(options), flat);
        assert_eq!(Doc { ..neutral }.print(options), flat);
        assert_decoded_prints(Doc { ..neutral }, options);
    }

    let nested = neutral_after_forced_line(&allocator, true, |writer| {
        let group = record(writer, write_neutral_group);
        writer.write_fragment(group);
    });
    assert_eq!(nested.print(narrow), flat);

    let wrapped = neutral_after_forced_line(&allocator, true, |writer| {
        let text = record(writer, |writer| writer.text("x"));
        writer.write_fragment(writer.group_fragment(false, text));
    });
    assert_eq!(Doc { ..wrapped }.print(narrow), flat);
    assert_decoded_prints(wrapped, narrow);

    let projected = neutral_after_forced_line(&allocator, true, |writer| {
        let group = record(writer, write_neutral_group);
        writer.write_flat_fragment(group.try_flat().unwrap());
    });
    assert_eq!(projected.print(narrow), broken);

    let text = neutral_after_forced_line(&allocator, true, |writer| writer.text("x"));
    assert_eq!(text.print(narrow), broken);
}

fn retained_pair(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let pair = record(&mut writer, |writer| write_pair(writer, "aa", "bb"));
    writer.write_fragment(pair);
    writer.text(";");
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn retained_fill(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let inner = record(&mut writer, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| write_pair(writer, "a", "b"));
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| writer.text("x"));
        });
    });
    let outer = record(&mut writer, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| writer.write_fragment(inner));
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| writer.text("y"));
        });
    });
    writer.text("prefix:");
    writer.hard_line();
    writer.write_fragment(outer);
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn retained_fill_suffix(width: u16, inherited: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let (group, ()) = writer
        .record_group_with_value(|writer| {
            let group = writer.next_group_id();
            writer.group_with_id(GroupRequest::Expanded, Some(group), |writer| {
                writer.fill(|writer| {
                    writer.fill_entry(|writer| writer.text("aa"));
                    writer.fill_entry(Writer::line);
                    let (entry, ()) = writer.fill_entry_with_handle(|writer| {
                        writer.group(false, |writer| writer.text("bb"));
                    });
                    writer.extend_fill_entry(entry, |writer| {
                        writer.if_break_for(ConditionTarget::Group(group), "!");
                        writer.if_flat_for(ConditionTarget::Group(group), ".");
                    });
                });
            });
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap();
    let fragment = if inherited {
        group.contents()
    } else {
        group.grouped()
    };
    writer.text(">");
    writer.hard_line();
    writer.write_fragment(fragment);
    writer.hard_line();
    writer.write_fragment(fragment);
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

#[test]
fn retained_fill_suffixes() {
    assert_eq!(retained_fill_suffix(6, false), ">\naa bb!\naa bb!");

    assert_eq!(retained_fill_suffix(6, true), ">\naa bb!\naa bb!");

    assert_eq!(retained_fill_suffix(5, false), ">\naa\nbb!\naa\nbb!");

    assert_eq!(retained_fill_suffix(5, true), ">\naa\nbb!\naa\nbb!");
}

fn rejected_candidate(options: PrintOptions, alternatives: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let (preferred, first) = writer
        .record_with_value(|writer| {
            let group = writer.named_group(false, |writer| {
                writer.text("a");
                writer.indent(|writer| {
                    writer.align(3, |writer| {
                        writer.line_suffix(|writer| write_comment_suffix(writer, "// rejected"));
                        writer.text("too wide for the available line");
                        writer.hard_line();
                        writer.text("unselected");
                    })
                });
            });
            Ok::<_, std::convert::Infallible>(group)
        })
        .unwrap();
    let (fallback, selected) = writer
        .record_with_value(|writer| {
            let group = writer.named_group(true, |writer| {
                writer.text("a");
                writer.indent(|writer| {
                    writer.line();
                    writer.text("b");
                });
            });
            Ok::<_, std::convert::Infallible>(group)
        })
        .unwrap();
    if alternatives {
        writer.write_alternatives(&[preferred], fallback);
    } else {
        writer.write_fragment(fallback);
    }
    writer.indent_if_break(first, |writer| {
        writer.hard_line();
        writer.text("first");
    });
    writer.indent_if_break(selected, |writer| {
        writer.hard_line();
        writer.text("selected");
    });
    writer.finish().print(options)
}

#[test]
fn retained_scopes() {
    assert_eq!(retained_pair(9), "[aa, bb];");

    assert_eq!(retained_pair(8), "[\n  aa,\n  bb,\n];");

    assert_eq!(retained_fill(20), "prefix:\n[a, b] x y");

    assert_eq!(retained_fill(6), "prefix:\n[a, b]\nx\ny");
}

#[test]
fn candidate_state() {
    let narrow = PrintOptions {
        line_width: 8,
        ..PrintOptions::default()
    };
    assert_eq!(rejected_candidate(narrow, true), "a\n  b\n  selected");
    assert_eq!(
        rejected_candidate(narrow, true),
        rejected_candidate(narrow, false)
    );

    let tabs = PrintOptions {
        indent_style: IndentStyle::Tab,
        ..narrow
    };
    assert_eq!(rejected_candidate(tabs, true), "a\n\tb\n\tselected");
    assert_eq!(
        rejected_candidate(tabs, true),
        rejected_candidate(tabs, false)
    );
}

fn source_break_fill() -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let fragment = record(&mut writer, |writer| {
        writer.text("// required");
        writer.break_parent();
        writer.soft_line();
        writer.text("next");
    });
    writer.group(false, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| writer.write_fragment(fragment));
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| writer.text("tail"));
        });
    });
    writer.finish().print(PrintOptions::default())
}

fn source_break_candidate(expanded: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let preferred = record(&mut writer, |writer| {
        let contents = |writer: &mut Writer<'_>| {
            writer.text("// required");
            writer.break_parent();
            writer.soft_line();
            writer.text("next");
        };
        if expanded {
            writer.group(true, |writer| {
                contents(writer);
                writer.if_break(" broken");
            });
        } else {
            contents(writer);
        }
    });
    let fallback = record(&mut writer, |writer| writer.text("fallback"));
    writer.group(false, |writer| {
        writer.write_alternatives(&[preferred], fallback)
    });
    writer.finish().print(PrintOptions::default())
}

#[test]
fn retained_flat_scopes() {
    assert_eq!(source_break_fill(), "// requirednext tail");

    assert_eq!(source_break_candidate(false), "// requirednext");

    assert_eq!(source_break_candidate(true), "// required\nnext broken");

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let mandatory = record(&mut writer, |writer| {
        writer.text("a");
        writer.hard_line();
        writer.text("b");
    });
    assert!(mandatory.try_flat().is_none());
    let literal = record(&mut writer, |writer| writer.literal_text("a\nb"));
    assert!(literal.try_flat().is_none());
    let carriage_return = record(&mut writer, |writer| writer.literal_text("a\rb"));
    assert!(carriage_return.try_flat().is_none());

    let line_separator = record(&mut writer, |writer| writer.text("a\u{2028}b"));
    assert!(line_separator.try_flat().is_some());

    let paragraph_separator = record(&mut writer, |writer| writer.text("a\u{2029}b"));
    assert!(paragraph_separator.try_flat().is_some());

    let unicode = record(&mut writer, |writer| writer.text("宽文字"));
    assert!(unicode.try_flat().is_some());

    let tab = record(&mut writer, |writer| writer.text("a\tb"));
    assert!(tab.try_flat().is_some());

    let suffix = record(&mut writer, |writer| {
        writer.text("a");
        writer.line_suffix(|writer| write_comment_suffix(writer, "// kept"));
        writer.line();
        writer.text("b");
    });
    assert!(suffix.try_flat().is_none());
    let source_break = record(&mut writer, |writer| {
        writer.group(false, |writer| {
            writer.text("// required line");
            writer.break_parent();
            writer.soft_line();
            writer.text("next");
        })
    });
    assert!(source_break.try_flat().is_none());
    let compact = record(&mut writer, |writer| write_pair(writer, "a", "b"));
    let choices = record(&mut writer, |writer| {
        writer.write_alternatives(&[compact], mandatory)
    });
    let flat = choices.try_flat().unwrap();
    writer.group(false, |writer| {
        writer.text("before");
        writer.line();
        writer.write_flat_fragment(flat);
        writer.line();
        writer.text("after");
    });
    writer.hard_line();
    writer.write_fragment(mandatory);
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "before [a, b] after\na\nb"
    );

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let preferred = record(&mut writer, |writer| write_pair(writer, "first", "second"));
    let fallback = record(&mut writer, |writer| {
        writer.text("fallback");
        writer.hard_line();
        writer.text("break");
    });
    write_flat(&mut writer, |writer| {
        writer.write_alternatives(&[preferred], fallback)
    });
    assert_eq!(
        writer.finish().print(PrintOptions {
            line_width: 3,
            ..PrintOptions::default()
        }),
        "[first, second]"
    );

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let first = record(&mut writer, |writer| {
        writer.text("required");
        writer.hard_line();
        writer.text("line");
    });
    let fallback = record(&mut writer, |writer| writer.text("flat"));
    let choices = record(&mut writer, |writer| {
        writer.write_alternatives(&[first], fallback)
    });
    assert!(choices.try_flat().is_none());
    writer.write_fragment(choices);
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "required\nline"
    );
}

fn choice_continuation(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let preferred = record(&mut writer, |writer| writer.text("abc"));
    let fallback = record(&mut writer, |writer| {
        writer.group(true, |writer| {
            writer.text("a");
            writer.line();
            writer.text("b");
        })
    });
    let choices = record(&mut writer, |writer| {
        writer.write_alternatives(&[preferred], fallback)
    });
    writer.group(false, |writer| {
        writer.write_fragment(choices);
        writer.line();
        writer.if_flat("flat");
        writer.if_break("broken");
    });
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

#[test]
fn candidate_continuation() {
    assert_eq!(choice_continuation(8), "abc flat");
    assert_eq!(choice_continuation(7), "abc\nbroken");
    assert_eq!(choice_continuation(2), "a\nb\nbroken");
}

fn named_line_reuse(alternatives: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let (signature, group) = writer
        .record_with_value(|writer| {
            let group = writer.named_group(false, |writer| {
                writer.text("a");
                writer.line();
                writer.text("b");
            });
            Ok::<_, std::convert::Infallible>(group)
        })
        .unwrap();
    writer.text("123456");
    writer.write_fragment(signature);
    writer.hard_line();
    let fallback = record(&mut writer, |writer| {
        writer.write_fragment(signature);
        writer.soft_line_if_break(group);
        writer.text("123456");
    });
    if alternatives {
        let preferred = record(&mut writer, |writer| writer.text("rejected candidate"));
        writer.write_alternatives(&[preferred], fallback);
    } else {
        writer.write_fragment(fallback);
    }
    writer.finish().print(PrintOptions {
        line_width: 8,
        ..PrintOptions::default()
    })
}

#[test]
fn named_line_scopes() {
    // The continuation sees the previous printed binding while the reused group
    // is measured; accepting that group then changes the named condition to flat.
    assert_eq!(named_line_reuse(false), "123456a\nb\na b123456");
    assert_eq!(named_line_reuse(true), named_line_reuse(false));

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let (named, id) = writer
        .record_with_value(|writer| {
            let id = writer.named_group(false, |writer| writer.text("a"));
            Ok::<_, std::convert::Infallible>(id)
        })
        .unwrap();
    writer.group(true, |writer| {
        writer.write_fragment(named);
        writer.soft_line_if_break(id);
        writer.text("b");
    });
    let fragment = record(&mut writer, |writer| {
        writer.named_group(true, |writer| writer.text("c"));
        writer.soft_line_if_break(id);
    });
    assert!(fragment.try_flat().is_none());
    writer.write_fragment(fragment);
    assert_eq!(writer.finish().print(PrintOptions::default()), "abc");

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let id = writer.named_group(true, |writer| writer.text("a"));
    writer.group(false, |writer| {
        writer.soft_line_if_break(id);
        writer.text("b");
    });
    assert_eq!(writer.finish().print(PrintOptions::default()), "ab");
}

#[test]
fn alternative_expansion_boundaries() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let preferred = record(&mut writer, |writer| {
        writer.group(true, |writer| {
            writer.text("body");
            writer.line();
            writer.text("value");
        });
    });
    let fallback = record(&mut writer, |writer| writer.text("fallback"));
    let scope = record(&mut writer, |writer| {
        writer.write_alternatives(&[preferred], fallback)
    });
    assert!(preferred.preferred_breaks());
    assert!(!scope.preferred_breaks());
    writer.group(false, |writer| {
        writer.text("head ");
        writer.if_flat("F");
        writer.write_fragment(scope);
        writer.if_flat(" tail");
    });
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "head Fbody\nvalue tail"
    );

    let mut writer = Writer::new(&allocator);
    let normal = preferred;
    let inherited = record(&mut writer, |writer| {
        writer.write_alternatives(&[normal], fallback);
    });
    assert!(!inherited.preferred_breaks());
    let flat = inherited
        .try_flat()
        .expect("expansion metadata permits a flat view");
    writer.write_flat_fragment(flat);
    assert_eq!(writer.finish().print(PrintOptions::default()), "body value");
}

fn write_pliteral_space_pair(writer: &mut Writer<'_>) {
    writer.group_with_request(GroupRequest::Expanded, |writer| {
        writer.text("a");
        writer.line();
        writer.text("bbb");
    });
}

fn conditional_group_document(request: GroupRequest, width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let candidate = record(&mut writer, |writer| {
        writer.group_with_request(request, |writer| {
            writer.group(false, write_pliteral_space_pair);
        });
    });
    let fallback = record(&mut writer, |writer| writer.text("fallback"));
    writer.write_alternatives(&[candidate], fallback);
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

#[test]
fn conditional_group_scopes() {
    assert_eq!(conditional_group_document(GroupRequest::Auto, 4), "a\nbbb");

    assert_eq!(conditional_group_document(GroupRequest::Auto, 5), "a\nbbb");

    assert_eq!(
        conditional_group_document(GroupRequest::Expanded, 4),
        "a\nbbb"
    );

    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group_with_request(GroupRequest::Expanded, |writer| {
        write_pliteral_space_pair(writer);
        writer.line();
        write_pliteral_space_pair(writer);
    });
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "a\nbbb\na\nbbb"
    );
}

fn conditional_named_document(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let (candidate, id) = writer
        .record_with_value(|writer| {
            let id = writer.group(false, |writer| {
                let id = writer.named_group_with_request(GroupRequest::Expanded, |writer| {
                    writer.text("a");
                    writer.line();
                    writer.if_flat("ffff");
                    writer.if_break("b");
                });
                writer.soft_line_if_break(id);
                writer.text("cc");
                id
            });
            Ok::<_, std::convert::Infallible>(id)
        })
        .unwrap();
    let fallback = record(&mut writer, |writer| writer.text("fallback"));
    writer.write_alternatives(&[candidate], fallback);
    writer.indent_if_break(id, |writer| {
        writer.hard_line();
        writer.text("after");
    });
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

#[test]
fn conditional_named_scopes() {
    assert_eq!(conditional_named_document(8), "a\nb\ncc\n  after");

    assert_eq!(conditional_named_document(7), "a\nb\ncc\n  after");
}

fn conditional_nested_alternative(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let preserved = record(&mut writer, write_pliteral_space_pair);
    let unused = record(&mut writer, |writer| writer.text("unused"));
    let candidate = record(&mut writer, |writer| {
        writer.group(false, |writer| {
            writer.write_alternatives(&[preserved], unused);
        });
    });
    let fallback = record(&mut writer, |writer| writer.text("fallback"));
    writer.write_alternatives(&[candidate], fallback);
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn conditional_continuation(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let candidate = record(&mut writer, |writer| writer.text("aaa"));
    let fallback = record(&mut writer, |writer| writer.text("k"));
    let continuation = record(&mut writer, |writer| {
        writer.if_break("!");
        writer.group_with_request(GroupRequest::Expanded, |writer| {
            writer.text("x");
            writer.line();
            writer.text("long value");
        });
    });
    writer.write_alternatives(&[candidate], fallback);
    writer.write_fragment(continuation);
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

fn conditional_choice_continuation() -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let first = record(&mut writer, |writer| writer.text("aaa"));
    let first_fallback = record(&mut writer, |writer| writer.text("k"));
    let second = record(&mut writer, write_pliteral_space_pair);
    let second_fallback = record(&mut writer, |writer| writer.text("z"));
    writer.group(false, |writer| {
        writer.write_alternatives(&[first], first_fallback);
        writer.write_alternatives(&[second], second_fallback);
    });
    writer.finish().print(PrintOptions {
        line_width: 4,
        ..PrintOptions::default()
    })
}

#[test]
fn conditional_candidate_boundaries() {
    assert_eq!(conditional_nested_alternative(4), "a\nbbb");

    assert_eq!(conditional_nested_alternative(5), "a\nbbb");

    assert_eq!(conditional_continuation(5), "aaa!x\nlong value");

    assert_eq!(conditional_continuation(4), "k!x\nlong value");

    assert_eq!(conditional_choice_continuation(), "aaaa\nbbb");
}

fn conditional_fill_document() -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let candidate = record(&mut writer, write_pliteral_space_pair);
    let fallback = record(&mut writer, |writer| writer.text("fallback"));
    writer.fill(|writer| {
        writer.fill_entry(|writer| {
            writer.write_alternatives(&[candidate], fallback);
            writer.if_flat("F");
            writer.if_break("B");
        });
        writer.fill_entry(Writer::line);
        writer.fill_entry(|writer| writer.text("z"));
    });
    writer.finish().print(PrintOptions::default())
}

fn conditional_display_group() -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let candidate = record(&mut writer, write_pliteral_space_pair);
    let fallback = record(&mut writer, |writer| writer.text("f"));
    writer.group(false, |writer| {
        writer.if_flat("F");
        writer.if_break("B");
        writer.write_alternatives(&[candidate], fallback);
        writer.line();
        writer.text("tail");
    });
    writer.finish().print(PrintOptions {
        line_width: 8,
        ..PrintOptions::default()
    })
}

#[test]
fn conditional_display_probes() {
    assert_eq!(conditional_fill_document(), "a\nbbbB\nz");

    assert_eq!(conditional_display_group(), "Fa\nbbb tail");
}

fn conditional_nested_layout(width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let preferred = record(&mut writer, |writer| writer.text("a"));
    let unused = record(&mut writer, |writer| writer.text("b"));
    let candidate = record(&mut writer, |writer| {
        writer.group(false, |writer| {
            writer.write_alternatives(&[preferred], unused);
            writer.line();
            writer.text("bbb");
        });
    });
    let fallback = record(&mut writer, |writer| writer.text("fallback"));
    writer.write_alternatives(&[candidate], fallback);
    writer.finish().print(PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    })
}

#[test]
fn conditional_retained_views() {
    assert_eq!(conditional_nested_layout(4), "fallback");

    assert_eq!(conditional_nested_layout(5), "a bbb");
}

#[test]
fn fill_entry_boundaries() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.fill_with_separator_policy(|writer| {
        let (entry, ()) = writer.fill_entry_with_handle(|writer| writer.text("first"));
        writer.extend_fill_entry(entry, |writer| writer.text("!"));
        writer.fill_entry(|writer| {
            writer.hard_line();
            writer.hard_line();
        });
        writer.fill_entry(|writer| writer.text("second"));
        ((), crate::FillSeparatorPolicy::CollapseEmptyLines)
    });
    assert_eq!(
        writer.finish().print(PrintOptions::default()),
        "first!\nsecond"
    );
}

fn remeasured_value(writer: &mut Writer<'_>) {
    writer.text("{");
    writer.indent(|writer| {
        writer.soft_line();
        writer.text("longName");
    });
    writer.soft_line();
    writer.text("}");
}

fn remeasured_group(writer: &mut Writer<'_>) {
    writer.group(false, remeasured_value);
}

fn remeasured_group_fragment(writer: &mut Writer<'_>) {
    let value = record(writer, remeasured_value);
    writer.write_fragment(writer.group_fragment(false, value));
}

fn remeasurement_document(
    write_line: impl FnOnce(&mut Writer<'_>),
    write_value: impl FnOnce(&mut Writer<'_>),
) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let line = record(&mut writer, write_line);
    writer.group(false, |writer| {
        writer.text("head");
        // A standard conditional group contains the branch's break propagation,
        // so this physical line still prints in an inherited flat mode.
        writer.write_alternatives(&[line], line);
        write_value(writer);
        writer.text(" tail");
    });
    writer.finish().print(PrintOptions {
        line_width: 12,
        ..PrintOptions::default()
    })
}

#[test]
fn forced_line_remeasurement() {
    let expected = "head\n{\n  longName\n} tail";

    assert_eq!(
        remeasurement_document(|writer| writer.hard_line(), remeasured_group),
        expected
    );

    assert_eq!(
        remeasurement_document(|writer| writer.literal_line(), remeasured_group),
        expected
    );

    assert_eq!(
        remeasurement_document(|writer| writer.literal_text("\r\n"), remeasured_group),
        expected
    );

    assert_eq!(
        remeasurement_document(|writer| writer.hard_line(), remeasured_group_fragment),
        expected
    );
}

fn fill_suffix_document(write: impl FnOnce(&mut Writer<'_>)) -> String {
    flat_width_document(4, |writer| {
        let suffix = record(writer, |writer| {
            writer.line_suffix(|writer| writer.fill(write));
        });
        writer.fill(|writer| {
            writer.fill_entry(|writer| writer.write_fragment(suffix));
        });
    })
}

#[test]
fn fill_measurement_boundaries() {
    let forced = remeasurement_document(
        |writer| writer.literal_line(),
        |writer| writer.fill(|writer| writer.fill_entry(remeasured_group)),
    );
    assert_eq!(forced, "head\n{\n  longName\n} tail");

    let propagated = flat_width_document(12, |writer| {
        writer.group(false, |writer| {
            writer.text("head");
            writer.literal_line();
            writer.fill(|writer| {
                writer.fill_entry(|writer| writer.group(false, remeasured_value));
            });
            writer.text(" tail");
        });
    });
    assert_eq!(propagated, "head\n{longName} tail");

    let suffix = fill_suffix_document(|writer| {
        writer.fill_entry(|writer| writer.text("aaaaa"));
        writer.fill_entry(Writer::line);
        writer.fill_entry(|writer| writer.text("b"));
    });
    assert_eq!(suffix, "aaaaa\nb");

    let forced_suffix = fill_suffix_document(|writer| {
        writer.fill_entry(|writer| writer.group(true, |writer| writer.text("a")));
        writer.fill_entry(Writer::line);
    });
    assert_eq!(forced_suffix, "a\n");

    let nested_lines = flat_width_document(4, |writer| {
        let inner = record(writer, |writer| {
            writer.fill(|writer| {
                writer.fill_entry(|writer| writer.text(" "));
                writer.fill_entry(Writer::line);
                writer.fill_entry(Writer::literal_line);
                writer.fill_entry(Writer::soft_line);
                writer.fill_entry(|writer| writer.text(" "));
            });
        });
        writer.fill(|writer| {
            writer.fill_entry(|writer| {
                writer.text("bb");
                writer.line();
                writer.write_fragment(inner);
            });
        });
    });
    assert_eq!(nested_lines, "bb   \n\n ");
}

#[test]
fn fill_after_separator_break() {
    let with_suffix = |width| {
        flat_width_document(width, |writer| {
            writer.fill(|writer| {
                writer.fill_entry(|writer| writer.text("x"));
                writer.fill_entry(Writer::hard_line);
                writer.fill_entry(remeasured_group);
                writer.fill_entry(|writer| {
                    writer.if_break("...");
                    writer.if_flat(" ");
                    writer.soft_line();
                });
                writer.fill_entry(|writer| writer.text("word"));
            });
        })
    };
    assert_eq!(with_suffix(12), "x\n{\n  longName\n}...\nword");

    assert_eq!(with_suffix(13), "x\n{longName}...\nword");

    let print = |forced| {
        flat_width_document(15, |writer| {
            writer.indent(|writer| {
                writer.indent(|writer| {
                    writer.hard_line();
                    writer.fill(|writer| {
                        writer.fill_entry(|writer| writer.text("{aaaaa}"));
                        writer.fill_entry(|writer| {
                            if forced {
                                writer.hard_line_without_break_parent();
                            } else {
                                writer.soft_line();
                            }
                        });
                        writer.fill_entry(|writer| writer.text("Done."));
                        let space = |writer: &mut Writer<'_>| {
                            writer.if_break("{\" \"}");
                            writer.if_flat(" ");
                            writer.soft_line();
                        };
                        writer.fill_entry(space);
                        writer.fill_entry(|writer| {
                            writer.group(false, |writer| {
                                writer.text("<b>");
                                writer.indent(|writer| {
                                    writer.soft_line();
                                    writer.text("bold");
                                });
                                writer.soft_line();
                                writer.text("</b>");
                            });
                        });
                        writer.fill_entry(space);
                        writer.fill_entry(|writer| writer.text("x"));
                    });
                });
            });
        })
    };
    let soft = print(false);
    let hard = print(true);
    // A hard line in flat mode invalidates the fit of the following group
    // even if an intervening separator also breaks.
    assert_eq!(
        soft,
        "\n    {aaaaa}\n    Done.{\" \"}\n    <b>bold</b>{\" \"}\n    x"
    );
    assert_eq!(
        hard,
        "\n    {aaaaa}\n    Done.{\" \"}\n    <b>\n      bold\n    </b>{\" \"}\n    x"
    );
}

#[test]
fn conditional_tab_text() {
    let allocator = Allocator::new();
    let options = PrintOptions {
        indent_style: IndentStyle::Tab,
        ..PrintOptions::default()
    };
    let mut writer = Writer::new(&allocator);
    writer.indent(|writer| {
        writer.align(2, |writer| {
            writer.hard_line();
            writer.if_break("\t");
            writer.text("x");
        });
    });
    let doc = writer.finish();
    assert_eq!(Doc { ..doc }.print(options), "\n\t  \tx");
    assert_decoded_prints(doc, options);
}

fn remeasured_fill_continuation(depth: u8) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let line = record(&mut writer, Writer::literal_line);
    let mut item = record(&mut writer, |writer| writer.group(false, remeasured_value));
    for _ in 0..depth {
        item = record(&mut writer, |writer| {
            writer.fill(|writer| writer.fill_entry(|writer| writer.write_fragment(item)));
        });
    }
    writer.group(false, |writer| {
        writer.text("head");
        writer.write_alternatives(&[line], line);
        writer.fill(|writer| {
            writer.fill_entry(|writer| writer.write_fragment(item));
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| writer.text("next"));
        });
    });
    writer.finish().print(PrintOptions {
        line_width: 12,
        ..PrintOptions::default()
    })
}

#[test]
fn fill_remeasurement_continuations() {
    assert_eq!(remeasured_fill_continuation(0), "head\n{longName}\nnext");

    assert_eq!(remeasured_fill_continuation(1), "head\n{longName}\nnext");

    assert_eq!(remeasured_fill_continuation(3), "head\n{longName}\nnext");
}

fn remeasured_fill_scope(request: GroupRequest) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.fill(|writer| {
        writer.fill_entry(|writer| {
            writer.text("first");
            writer.hard_line();
            writer.text("a");
        });
        writer.fill_entry(Writer::line);
        writer.fill_entry(|writer| {
            writer.group_with_request(request, |writer| {
                writer.text("force");
                writer.line();
                writer.text("group");
            });
        });
        writer.fill_entry(Writer::line);
        writer.fill_entry(|writer| {
            writer.group(false, |writer| {
                writer.text("longName");
                writer.line();
                writer.text("name");
            });
        });
    });
    writer.text(" tail");
    writer.finish().print(PrintOptions {
        line_width: 15,
        ..PrintOptions::default()
    })
}

#[test]
fn fill_remeasurement_scopes() {
    assert_eq!(
        remeasured_fill_scope(GroupRequest::Auto),
        "first\na force group\nlongName name tail"
    );

    assert_eq!(
        remeasured_fill_scope(GroupRequest::Expanded),
        "first\na force\ngroup\nlongName name tail"
    );

    assert_eq!(
        remeasured_fill_scope(GroupRequest::Expanded),
        "first\na force\ngroup\nlongName name tail"
    );
}

fn remeasured_fill_after_break(depth: u8) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let mut item = record(&mut writer, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| {
                writer.text("first");
                writer.literal_line();
                writer.text("a");
            });
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| writer.group(true, |writer| writer.text("force")));
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| {
                writer.text("{cccc");
                writer.line();
                writer.text("cccc}");
            });
        });
    });
    for _ in 0..depth {
        item = record(&mut writer, |writer| {
            writer.fill(|writer| writer.fill_entry(|writer| writer.write_fragment(item)));
        });
    }
    writer.write_fragment(item);
    writer.finish().print(PrintOptions {
        line_width: 10,
        ..PrintOptions::default()
    })
}

fn remeasured_fill_after_expansion() -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.fill(|writer| {
        writer.fill_entry(|writer| {
            writer.text("first");
            writer.hard_line();
            writer.group(true, |writer| writer.text("force:"));
            writer.fill(|writer| {
                writer.fill_entry(|writer| writer.text("abcdefgh"));
                writer.fill_entry(Writer::line);
                writer.fill_entry(|writer| {
                    writer.text("bb");
                    writer.line();
                    writer.text("longName");
                });
            });
        });
    });
    writer.finish().print(PrintOptions {
        line_width: 18,
        ..PrintOptions::default()
    })
}

fn remeasured_fill_after_measurement() -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let item = record(&mut writer, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| {
                writer.text("first");
                writer.hard_line();
                writer.text("a");
                writer.group(false, |_| {});
            });
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| writer.group(true, |writer| writer.text("force")));
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| writer.text("{}"));
        });
    });
    writer.fill(|writer| writer.fill_entry(|writer| writer.write_fragment(item)));
    writer.finish().print(PrintOptions {
        line_width: 10,
        ..PrintOptions::default()
    })
}

#[test]
fn fill_measurement_invalidation() {
    assert_eq!(
        remeasured_fill_after_break(0),
        "first\na force\n{cccc\ncccc}"
    );

    assert_eq!(
        remeasured_fill_after_break(1),
        "first\na force\n{cccc\ncccc}"
    );

    assert_eq!(
        remeasured_fill_after_break(3),
        "first\na force\n{cccc\ncccc}"
    );

    assert_eq!(
        remeasured_fill_after_expansion(),
        "first\nforce:abcdefgh\nbb longName"
    );

    assert_eq!(remeasured_fill_after_measurement(), "first\na force\n{}");
}

#[test]
fn decode_document() {
    let allocator = Allocator::new();
    let expected = independent_document(&allocator).print(PrintOptions::default());
    let bytes = independent_document(&allocator).encode();
    let actual = Doc::decode(&allocator, &bytes)
        .unwrap()
        .print(PrintOptions::default());
    assert_eq!(actual, expected);

    let mut writer = Writer::new(&allocator);
    let (shared, ()) = writer
        .record_with_value(|writer| {
            writer.text("世界");
            writer.line();
            writer.text("other");
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap();
    writer.group(false, |writer| {
        writer.write_fragment(shared);
        writer.line();
        writer.write_fragment(shared);
    });
    let doc = writer.finish();
    let bytes = Doc { ..doc }.encode();
    let actual = Doc::decode(&allocator, &bytes)
        .unwrap()
        .print(PrintOptions::default());
    let expected = doc.print(PrintOptions::default());
    assert_eq!(actual, expected);

    let mut writer = Writer::new(&allocator);
    writer.text("世界");
    writer.text("世界\0");
    writer.text("世界\0\0");
    writer.text("世界\0\0\0");
    assert_decoded_prints(writer.finish(), PrintOptions::default());

    let mut writer = Writer::new(&allocator);
    let aligned = record(&mut writer, |writer| writer.align(0, |_| {}));
    let empty = record(&mut writer, |_| {});
    writer.write_fragment(aligned);
    writer.write_fragment(empty);
    let expected = writer.finish().encode();
    let decoded = Doc::decode(&allocator, &expected).unwrap();
    assert_eq!(decoded.encode(), expected);

    // A producer may send a zero-width alignment explicitly.
    let references = [9, 1, 0, 0, 0, 9, 2, 0, 0, 0];
    let alignment = [6, 0, 0, 0, 0, 17, 6];
    let bytes = document_buffer(&[&references, &alignment, &[]], &[]);
    let decoded = Doc::decode(&allocator, &bytes).unwrap();
    assert_eq!(decoded.encode(), expected);
}

#[test]
fn decode_invalid_document() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.text("hello");
    let bytes = writer.finish().encode();

    for end in 0..bytes.len() {
        assert!(Doc::decode(&allocator, &bytes[..end]).is_err());
    }

    let mut unsupported = bytes.clone();
    unsupported[4] = 1;
    assert!(matches!(
        Doc::decode(&allocator, &unsupported),
        Err(super::DocumentBufferError::UnsupportedVersion(1))
    ));

    let mut invalid = bytes.clone();
    invalid[20] = 255;
    assert!(Doc::decode(&allocator, &invalid).is_err());

    let cycle = [
        b'S', b'W', b'C', b'D', 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 9, 0, 0, 0, 0,
    ];
    assert!(Doc::decode(&allocator, &cycle).is_err());
}

#[test]
fn document_label_data() {
    let allocator = Allocator::new();
    let document = doc(&allocator, |writer| {
        writer.label(LabelId(0), |writer| writer.text("fall"));
        writer.label(LabelId(0), |writer| writer.text("back"));
    });
    let options = PrintOptions::default();
    let layout = Doc { ..document }.encode();
    let empty: &[&[u8]] = &[];
    let plain = Doc { ..document }.encode_with_label_data(empty);
    assert_eq!(plain.unwrap(), layout);
    assert_eq!(
        Doc::decode(&allocator, &layout).unwrap().print(options),
        "fallback"
    );

    let records: [&[u8]; 2] = [b"\xff\0", b""];
    let encoded = document.encode_with_label_data(&records).unwrap();
    assert_eq!(&encoded[..layout.len()], layout);
    assert_eq!(
        &encoded[layout.len()..],
        &[14, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 0xff, 0, 0, 0, 0, 0],
    );
    let decoded = Doc::decode(&allocator, &encoded).unwrap();
    assert_eq!(Doc { ..decoded }.encode(), encoded);
    assert_eq!(decoded.print(options), "fallback");
}

#[test]
fn invalid_label_data() {
    let allocator = Allocator::new();
    let document = doc(&allocator, |writer| writer.label(LabelId(1), |_| {}));
    let plain = Doc { ..document }.encode();
    let start = plain.len();
    let one_record = Doc { ..document }.encode_with_label_data(&[b""]);
    assert!(matches!(
        one_record,
        Err(super::DocumentBufferError::InvalidDocument)
    ));

    let encoded = document.encode_with_label_data(&[b"", b""]).unwrap();
    for end in start + 1..encoded.len() {
        assert!(Doc::decode(&allocator, &encoded[..end]).is_err());
    }

    let mut extra = encoded.clone();
    extra.push(0);
    assert!(Doc::decode(&allocator, &extra).is_err());
    let length = (extra.len() - start - 4) as u32;
    extra[start..start + 4].copy_from_slice(&length.to_le_bytes());
    assert!(Doc::decode(&allocator, &extra).is_err());

    let mut long_record = encoded;
    long_record[start + 8..start + 12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(Doc::decode(&allocator, &long_record).is_err());

    let mut empty = plain.clone();
    empty.extend([4, 0, 0, 0, 0, 0, 0, 0]);
    assert!(Doc::decode(&allocator, &empty).is_err());

    let mut out_of_range = plain;
    out_of_range.extend([8, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
    assert!(Doc::decode(&allocator, &out_of_range).is_err());
}

fn assert_decoded_prints(doc: Doc<'_>, options: PrintOptions) {
    let allocator = doc.allocator;
    let encoded = Doc { ..doc }.encode();
    let decoded = Doc::decode(allocator, &encoded).unwrap();
    assert_eq!(decoded.print(options), doc.print(options));
}

fn states_layout(width: u16, request: GroupRequest, states: usize) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let contents = record(&mut writer, |writer| writer.text("CONTENTS"));
    let first = record(&mut writer, |writer| writer.text("0"));
    let middle = record(&mut writer, |writer| writer.text("M"));
    let last = record(&mut writer, |writer| writer.text("LAST"));
    let rest = if states == 1 {
        &[][..]
    } else {
        &[middle, last][..]
    };
    writer.write_group_with_states(request, None, contents, first, rest);
    let doc = writer.finish();
    let options = PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    };
    assert_decoded_prints(Doc { ..doc }, options);
    doc.print(options)
}

#[test]
fn group_states_layout() {
    assert_eq!(states_layout(80, GroupRequest::Auto, 3), "CONTENTS");
    assert_eq!(states_layout(1, GroupRequest::Auto, 3), "M");
    assert_eq!(states_layout(1, GroupRequest::Expanded, 3), "LAST");
    assert_eq!(states_layout(1, GroupRequest::Auto, 1), "0");
    assert_eq!(states_layout(80, GroupRequest::Auto, 1), "CONTENTS");
}

fn shared_states_layout(shared: bool) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let (recorded, ()) = writer
        .record_group_with_value(|writer| {
            writer.group(false, |writer| {
                writer.text("a");
                writer.line();
                writer.text("b");
                writer.break_parent();
            });
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap();
    let state = if shared {
        recorded.contents()
    } else {
        record(&mut writer, |writer| writer.text("state"))
    };
    let fallback = record(&mut writer, |writer| writer.text("fallback"));
    writer.write_group_with_states(
        GroupRequest::Auto,
        None,
        recorded.grouped(),
        state,
        &[fallback],
    );
    let doc = writer.finish();
    assert_decoded_prints(Doc { ..doc }, PrintOptions::default());
    doc.print(PrintOptions::default())
}

#[test]
fn group_states_analysis() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let id = writer.next_group_id();
    let contents = record(&mut writer, |writer| writer.text("primary"));
    let fallback = record(&mut writer, |writer| writer.text("fallback"));
    writer.write_group_with_states(
        GroupRequest::Expanded,
        Some(id),
        contents,
        contents,
        &[fallback],
    );
    let doc = writer.finish();
    assert!(doc.root.has_source_groups());
    assert!(!doc.root.requires_group_analysis());
    assert_eq!(doc.print(PrintOptions::default()), "fallback");

    let mut writer = Writer::new(&allocator);
    writer.write_group_with_states(GroupRequest::Auto, None, contents, fallback, &[]);
    let doc = writer.finish();
    assert!(doc.root.requires_group_analysis());
    assert_eq!(doc.print(PrintOptions::default()), "primary");

    let mut writer = Writer::new(&allocator);
    let shared = record(&mut writer, |writer| {
        writer.group(false, |writer| {
            writer.text("a");
            writer.line();
            writer.text("b");
            writer.break_parent();
        });
    });
    let states = [shared, fallback];
    let options = PrintOptions::default();
    for rest in [&states[..1], &states[..]] {
        let mut writer = Writer::new(&allocator);
        writer.write_group_with_states(GroupRequest::Auto, None, shared, contents, rest);
        let doc = writer.finish();
        assert!(doc.root.has_source_groups());
        assert!(!doc.root.requires_group_analysis());
        assert_eq!(Doc { ..doc }.print(options), "a\nb");

        let encoded = doc.encode();
        let decoded = Doc::decode(&allocator, &encoded).unwrap();
        assert!(!decoded.root.requires_group_analysis());
        assert_eq!(decoded.print(options), "a\nb");
    }
}

#[test]
fn group_states_shared_propagation() {
    assert_eq!(shared_states_layout(false), "a b");
    assert_eq!(shared_states_layout(true), "a\nb");
}

#[test]
fn group_layout_codec() {
    let allocator = Allocator::new();
    let wide = PrintOptions::default();
    let narrow = PrintOptions {
        line_width: 1,
        ..wide
    };
    let mut writer = Writer::new(&allocator);
    let id = writer.next_group_id();
    let primary = record(&mut writer, |writer| writer.text("PRIMARY"));
    let unused = record(&mut writer, |writer| writer.label(LabelId(1), |_| ()));
    let middle = record(&mut writer, |writer| writer.text("m"));
    let fallback = record(&mut writer, |writer| writer.text("z"));
    writer.write_group_with_states(
        GroupRequest::Auto,
        Some(id),
        primary,
        unused,
        &[middle, fallback],
    );
    let document = writer.finish();
    let raw = Doc { ..document }.encode();
    let labeled = document.encode_with_label_data(&[b"", b""]).unwrap();
    assert!(labeled.starts_with(&raw));
    let decoded = Doc::decode(&allocator, &raw).unwrap();
    assert_eq!(Doc { ..decoded }.encode(), raw);
    let incomplete = Doc { ..decoded }.encode_with_label_data(&[b""]);
    assert!(matches!(
        incomplete,
        Err(super::DocumentBufferError::InvalidDocument)
    ));
    assert_eq!(Doc { ..decoded }.print(wide), "PRIMARY");
    assert_eq!(decoded.print(narrow), "m");

    let mut writer = Writer::new(&allocator);
    let id = writer.next_group_id();
    writer.write_group_with_states(GroupRequest::Expanded, Some(id), primary, fallback, &[]);
    let encoded = writer.finish().encode();
    let output = Doc::decode(&allocator, &encoded).unwrap().print(narrow);
    assert_eq!(output, "z");

    let singleton = document_buffer(&[&[10, 1, 0, 0, 0, 1, 0, 0, 0], &[2, 0]], &[]);
    let decoded = Doc::decode(&allocator, &singleton).unwrap().encode();
    let mut writer = Writer::new(&allocator);
    let state = record(&mut writer, Writer::line);
    writer.write_group_with_states(GroupRequest::Auto, None, state, state, &[]);
    assert_eq!(decoded, writer.finish().encode());

    let mut writer = Writer::new(&allocator);
    let original = record(&mut writer, |writer| {
        writer.text("x");
        writer.hard_line();
    });
    writer.write_alternatives(&[original], fallback);
    let stripped = writer.finish().strip_trailing_hardline();
    let raw = Doc { ..stripped }.encode();
    assert!(!stripped.has_line_breaks());
    let native_output = Doc::decode(&allocator, &raw).unwrap().print(wide);
    assert_eq!(native_output, "x");
}

#[test]
fn group_states_inactive_layouts() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let primary = record(&mut writer, |writer| writer.text("p"));
    let unused = record(&mut writer, |writer| {
        writer.align_text(">", |writer| {
            writer.trim();
            writer.hard_line();
        });
    });
    let fallback = record(&mut writer, |writer| writer.text("z"));
    writer.group(false, |writer| {
        writer.text("a");
        writer.line();
        writer.write_group_with_states(GroupRequest::Auto, None, primary, unused, &[fallback]);
    });
    let document = writer.finish();
    assert_decoded_prints(Doc { ..document }, PrintOptions::default());
    assert_eq!(document.print(PrintOptions::default()), "a p");
}

fn group_fill_layout(source_storage: bool, width: u16) -> String {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let primary = record(&mut writer, |writer| {
        writer.text("a");
        writer.line();
        writer.text("b");
    });
    let fallback = record(&mut writer, |writer| writer.text("z"));
    writer.group(false, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| writer.text("p"));
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| {
                if source_storage {
                    writer.write_group_with_states(
                        GroupRequest::Auto,
                        None,
                        primary,
                        primary,
                        &[fallback],
                    );
                } else {
                    writer.write_alternatives(&[primary], fallback);
                }
            });
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| writer.text("q"));
        });
    });
    let document = writer.finish();
    let options = PrintOptions {
        line_width: width,
        ..PrintOptions::default()
    };
    assert_decoded_prints(Doc { ..document }, options);
    document.print(options)
}

#[test]
fn group_layouts_and_fill() {
    for source_storage in [false, true] {
        assert_eq!(group_fill_layout(source_storage, 80), "p a b q");

        assert_eq!(group_fill_layout(source_storage, 6), "p a b\nq");

        assert_eq!(group_fill_layout(source_storage, 1), "p\nz\nq");
    }
}

#[test]
fn group_states_modes_and_barriers() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let id = writer.next_group_id();
    let contents = record(&mut writer, |writer| {
        writer.text("a");
        writer.line();
        writer.if_break_for(ConditionTarget::Group(id), "B");
        writer.if_flat_for(ConditionTarget::Group(id), "F");
    });
    let state = record(&mut writer, |writer| {
        writer.text("s");
        writer.line();
        writer.if_break_for(ConditionTarget::Group(id), "B");
    });
    writer.write_group_with_states(GroupRequest::Expanded, Some(id), contents, state, &[]);
    let doc = writer.finish();
    assert_decoded_prints(Doc { ..doc }, PrintOptions::default());
    assert_eq!(doc.print(PrintOptions::default()), "s\nB");

    let mut writer = Writer::new(&allocator);
    let contents = record(&mut writer, |writer| writer.text("C"));
    let state = record(&mut writer, Writer::break_parent);
    writer.group(false, |writer| {
        writer.text("a");
        writer.line();
        writer.write_group_with_states(GroupRequest::Auto, None, contents, state, &[]);
    });
    let doc = writer.finish();
    assert_decoded_prints(Doc { ..doc }, PrintOptions::default());
    assert_eq!(doc.print(PrintOptions::default()), "a C");

    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.text("a");
        writer.line();
        writer.write_group_with_states(GroupRequest::Expanded, None, contents, state, &[]);
    });
    let doc = writer.finish();
    assert_decoded_prints(Doc { ..doc }, PrintOptions::default());
    assert_eq!(doc.print(PrintOptions::default()), "a\n");
}

#[test]
fn group_states_shared_parent_propagation() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let inner = record(&mut writer, |writer| {
        writer.group(false, |writer| {
            writer.text("a");
            writer.line();
            writer.text("b");
            writer.break_parent();
        });
    });
    let contents = record(&mut writer, |writer| writer.text("C"));
    writer.write_group_with_states(GroupRequest::Auto, None, contents, inner, &[]);
    writer.group(false, |writer| {
        writer.line();
        writer.write_fragment(inner);
    });
    let doc = writer.finish();
    assert_decoded_prints(Doc { ..doc }, PrintOptions::default());
    assert_eq!(doc.print(PrintOptions::default()), "C\na\nb");
}

#[test]
fn group_states_inherited_flat() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let contents = record(&mut writer, |writer| {
        writer.text("C");
        writer.line();
        writer.text("D");
    });
    let fallback = record(&mut writer, |writer| writer.text("LAST"));
    let inner = record(&mut writer, |writer| {
        writer.write_group_with_states(GroupRequest::Expanded, None, contents, fallback, &[]);
    });
    let outer_state = record(&mut writer, |writer| writer.text("state"));
    writer.group(false, |writer| {
        writer.write_group_with_states(GroupRequest::Auto, None, inner, outer_state, &[]);
    });
    let doc = writer.finish();
    assert_decoded_prints(Doc { ..doc }, PrintOptions::default());
    assert_eq!(doc.print(PrintOptions::default()), "C\nD");
}

#[test]
fn group_states_invalid_buffers() {
    let allocator = Allocator::new();
    let invalid_flags = document_buffer(&[&[22, 4, 0, 0, 0, 0, 0, 0, 0, 0]], &[]);
    assert!(Doc::decode(&allocator, &invalid_flags).is_err());
    let empty = document_buffer(&[&[22, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0], &[]], &[]);
    assert!(Doc::decode(&allocator, &empty).is_err());
    let cycle = document_buffer(&[&[22, 0, 0, 0, 0, 0, 0, 0, 0, 0]], &[]);
    assert!(Doc::decode(&allocator, &cycle).is_err());
    let missing_ref = document_buffer(&[&[22, 2, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0], &[]], &[]);
    assert!(Doc::decode(&allocator, &missing_ref).is_err());
    let no_states = document_buffer(&[&[22, 0, 0, 0, 0, 0, 1, 0, 0, 0], &[2, 0]], &[]);
    assert_eq!(
        Doc::decode(&allocator, &no_states)
            .unwrap()
            .print(PrintOptions::default()),
        " "
    );
}

#[test]
fn group_request_codec() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.break_parent();
        writer.line();
    });
    let doc = writer.finish();
    let bytes = Doc { ..doc }.encode();
    let decoded = Doc::decode(&allocator, &bytes).unwrap();
    assert_eq!(decoded.print(PrintOptions::default()), "\n");
    assert_eq!(doc.print(PrintOptions::default()), "\n");

    let mut writer = Writer::new(&allocator);
    writer.group(true, Writer::line);
    let doc = writer.finish();
    let bytes = Doc { ..doc }.encode();
    let decoded = Doc::decode(&allocator, &bytes).unwrap();
    assert_eq!(decoded.print(PrintOptions::default()), "\n");
    assert_eq!(doc.print(PrintOptions::default()), "\n");

    let mut writer = Writer::new(&allocator);
    let child = record(&mut writer, |writer| {
        writer.break_parent();
        writer.line();
    });
    let grouped = writer.group_fragment(false, child);
    writer.write_fragment(grouped);
    let doc = writer.finish();
    let bytes = Doc { ..doc }.encode();
    let decoded = Doc::decode(&allocator, &bytes).unwrap();
    assert_eq!(decoded.print(PrintOptions::default()), "\n");
    assert_eq!(doc.print(PrintOptions::default()), "\n");
}

#[test]
fn decode_line_requests() {
    let allocator = Allocator::new();
    let wide = PrintOptions::default();
    let narrow = PrintOptions {
        line_width: 0,
        ..wide
    };
    let crlf = PrintOptions {
        line_ending: LineEnding::CrLf,
        ..wide
    };
    for options in [wide, narrow, crlf] {
        let doc = line_request_document(&allocator, Writer::hard_line_without_break_parent);
        assert_decoded_prints(doc, options);

        let doc = line_request_document(&allocator, Writer::literal_line_without_break_parent);
        assert_decoded_prints(doc, options);

        let doc = indented_line_doc(&allocator, Writer::hard_line_without_break_parent);
        assert_decoded_prints(doc, options);

        let doc = indented_line_doc(&allocator, Writer::literal_line_without_break_parent);
        assert_decoded_prints(doc, options);
    }
}

#[test]
fn decode_multiline_text() {
    let allocator = Allocator::new();
    let wide = PrintOptions::default();
    let narrow = PrintOptions {
        line_width: 5,
        ..wide
    };
    let crlf = PrintOptions {
        line_ending: LineEnding::CrLf,
        ..narrow
    };
    let cr = PrintOptions {
        line_ending: LineEnding::Cr,
        ..narrow
    };
    for options in [wide, narrow, crlf, cr] {
        let doc = text_layout_document(&allocator, |writer| writer.text("a\r\nb\rc"));
        assert_decoded_prints(doc, options);

        let doc = text_layout_document(&allocator, |writer| writer.literal_text("a\r\nb\rc"));
        assert_decoded_prints(doc, options);

        let mut writer = Writer::new(&allocator);
        let shared = record(&mut writer, |writer| writer.text_copied("界\nλ"));
        writer.write_fragment(shared);
        writer.group(false, |writer| {
            writer.if_flat("x\ny");
            writer.if_break("b\rc");
            writer.write_fragment(shared);
        });
        assert_decoded_prints(writer.finish(), options);
    }
}

#[test]
fn decode_layout_scopes() {
    let allocator = Allocator::new();
    let options = PrintOptions {
        line_width: 5,
        ..PrintOptions::default()
    };

    let mut writer = Writer::new(&allocator);
    writer.group(false, |writer| {
        writer.text("a");
        writer.indent(|writer| {
            writer.line();
            writer.text("bcde");
        });
    });
    assert_decoded_prints(writer.finish(), options);

    let mut writer = Writer::new(&allocator);
    let id = writer.named_group(false, |writer| {
        writer.text("abc");
        writer.line();
        writer.text("def");
    });
    writer.indent_if_break(id, |writer| {
        writer.line();
        writer.text("x");
    });
    assert_decoded_prints(writer.finish(), options);

    let mut writer = Writer::new(&allocator);
    writer.fill(|writer| {
        writer.fill_entry(|writer| writer.text("abc"));
        writer.fill_entry(|writer| writer.line());
        writer.fill_entry(|writer| writer.text("def"));
    });
    assert_decoded_prints(writer.finish(), options);

    let mut writer = Writer::new(&allocator);
    writer.text("abc");
    writer.line_suffix(|writer| writer.text("!"));
    writer.line_suffix_boundary();
    writer.text("def");
    assert_decoded_prints(writer.finish(), options);
}

#[test]
fn decode_branch_documents() {
    let allocator = Allocator::new();
    let options = PrintOptions {
        line_width: 3,
        ..PrintOptions::default()
    };

    let mut writer = Writer::new(&allocator);
    let (broken, ()) = writer
        .record_with_value(|writer| {
            writer.text("broken");
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap();
    let (flat, ()) = writer
        .record_with_value(|writer| {
            writer.text("flat");
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap();
    writer.group(false, |writer| {
        writer.if_break_doc(ConditionTarget::Current, broken, flat)
    });
    assert_decoded_prints(writer.finish(), options);

    let mut writer = Writer::new(&allocator);
    let (first, ()) = writer
        .record_with_value(|writer| {
            writer.text("long");
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap();
    let (fallback, ()) = writer
        .record_with_value(|writer| {
            writer.text("a");
            writer.hard_line();
            writer.text("b");
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap();
    writer.write_alternatives(&[first], fallback);
    assert_decoded_prints(writer.finish(), options);
}

fn document_buffer(fragments: &[&[u8]], pool: &[u8]) -> Vec<u8> {
    let mut bytes = b"SWCD".to_vec();
    bytes.extend(0u32.to_le_bytes());
    bytes.extend((fragments.len() as u32).to_le_bytes());
    bytes.extend((pool.len() as u32).to_le_bytes());
    for fragment in fragments {
        bytes.extend((fragment.len() as u32).to_le_bytes());
        bytes.extend(*fragment);
    }
    bytes.extend(pool);
    bytes
}

#[test]
fn decode_text_instructions() {
    let allocator = Allocator::new();
    let options = PrintOptions {
        line_width: 1,
        ..PrintOptions::default()
    };

    let bytes = document_buffer(&[&[0, 0, 0, 0, 0, 0, 0, 0, 0]], &[]);
    let document = Doc::decode(&allocator, &bytes).unwrap();
    assert_eq!(Doc { ..document }.print(options), "");

    // Empty Text must not commit a deferred line space during measurement.
    let document = doc(&allocator, |writer| {
        writer.group(false, |writer| {
            writer.text("a");
            writer.line();
            writer.write_doc(&document);
        });
    });
    let bytes = document.encode();
    let document = Doc::decode(&allocator, &bytes).unwrap();
    assert_eq!(Doc { ..document }.print(options), "a ");
    let cleaned = document.clean();
    assert_eq!(cleaned.print(options), "a ");
}

#[test]
fn decode_fragment_limits() {
    let allocator = Allocator::new();

    let mut bytes = document_buffer(&[&[]], &[]);
    bytes[12..16].copy_from_slice(&1u32.to_le_bytes());
    assert!(matches!(
        Doc::decode(&allocator, &bytes),
        Err(super::DocumentBufferError::InvalidDocument)
    ));

    // Exercise the first unrepresentable table without allocating its input.
    let count = isize::MAX as usize / size_of::<[usize; 4]>() + 1;
    let table = super::decode::fragment_table::<[usize; 4]>(count);
    assert!(matches!(
        table,
        Err(super::DocumentBufferError::LimitExceeded)
    ));
}

#[test]
fn decode_invalid_wire_scopes() {
    let allocator = Allocator::new();

    let bytes = document_buffer(&[&[3, 2, 0, 0, 0, 0, 17, 3]], &[]);
    assert!(Doc::decode(&allocator, &bytes).is_err());

    let bytes = document_buffer(&[&[2, 9]], &[]);
    assert!(Doc::decode(&allocator, &bytes).is_err());

    let bytes = document_buffer(&[&[32, 0, 0, 0, 0, 1, 0, 0, 0, 17, 4]], b"x");
    assert!(Doc::decode(&allocator, &bytes).is_err());

    let bytes = document_buffer(&[&[4, 17, 3]], &[]);
    assert!(Doc::decode(&allocator, &bytes).is_err());

    let bytes = document_buffer(&[&[31, 2, 1, 1, 0, 0, 0, 1, 0, 0, 0], &[]], &[]);
    assert!(Doc::decode(&allocator, &bytes).is_err());

    let bytes = document_buffer(&[&[31, 0, 65, 1, 0, 0, 0, 1, 0, 0, 0], &[]], &[]);
    assert!(Doc::decode(&allocator, &bytes).is_err());

    let bytes = document_buffer(&[&[31, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0], &[]], &[]);
    assert!(Doc::decode(&allocator, &bytes).is_err());

    let bytes = document_buffer(&[&[30, 0, 0, 1, 0, 17, 30]], &[]);
    assert!(matches!(
        Doc::decode(&allocator, &bytes),
        Err(super::DocumentBufferError::LimitExceeded)
    ));

    let bytes = document_buffer(&[&[], &[9, 1, 0, 0, 0]], &[]);
    assert!(Doc::decode(&allocator, &bytes).is_err());

    let bytes = document_buffer(&[&[0, 0, 0, 0, 0, 1, 0, 0, 0]], &[0xff]);
    assert!(Doc::decode(&allocator, &bytes).is_err());

    let bytes = document_buffer(&[&[12, 17, 12]], &[]);
    assert!(Doc::decode(&allocator, &bytes).is_err());

    let bytes = document_buffer(&[&[11, 14, 12, 17, 12, 17, 14, 17, 11]], &[]);
    assert!(Doc::decode(&allocator, &bytes).is_err());
}

#[test]
fn decode_shared_fill_entries() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let (entry, ()) = writer
        .record_with_value(|writer| {
            writer.fill_entry(|writer| writer.text("item"));
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap();
    writer.fill(|writer| writer.write_fragment(entry));
    assert_decoded_prints(writer.finish(), PrintOptions::default());

    let document = doc(&allocator, |writer| {
        writer.fill(|writer| writer.fill_entry(|writer| writer.write_fragment(entry)))
    });
    let bytes = document.encode();
    assert!(Doc::decode(&allocator, &bytes).is_err());
}

#[test]
fn decode_fill_ownership() {
    let allocator = Allocator::new();
    let document = doc(&allocator, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| {
                writer.fill_entry(|_| ());
                writer.fill_entry(|_| ());
            });
        });
    });
    let bytes = document.encode();
    assert!(Doc::decode(&allocator, &bytes).is_err());

    let mut writer = Writer::new(&allocator);
    let entry = record(&mut writer, |writer| writer.fill_entry(|_| ()));
    let empty = record(&mut writer, |_| ());
    writer.fill(|writer| {
        writer.fill_entry(|writer| {
            writer.if_break_doc(ConditionTarget::Current, entry, empty);
        });
    });
    let bytes = writer.finish().encode();
    assert!(Doc::decode(&allocator, &bytes).is_err());

    let document = doc(&allocator, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| {
                writer.fill(|writer| writer.fill_entry(|writer| writer.text("a")));
            });
        });
    });
    assert_decoded_prints(Doc { ..document }, PrintOptions::default());
    assert_eq!(document.print(PrintOptions::default()), "a");

    let document = doc(&allocator, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| {
                writer.fill(|writer| writer.fill_entry(|_| ()));
                writer.fill_entry(|_| ());
            });
        });
    });
    let bytes = document.encode();
    assert!(Doc::decode(&allocator, &bytes).is_err());
}

#[test]
fn decode_sparse_group_ids() {
    let allocator = Allocator::new();
    let bytes = document_buffer(
        &[&[7, 0, 255, 255, 255, 255, 0, 0, 0, 0, 0, 1, 0, 0, 0, 17, 4]],
        b"x",
    );
    let decoded = Doc::decode(&allocator, &bytes)
        .unwrap()
        .print(PrintOptions::default());
    assert_eq!(decoded, "");
}

#[test]
fn decode_text_work_limit() {
    let allocator = Allocator::new();

    let bytes = document_buffer(
        &[&[0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]],
        b"abc",
    );
    let decoded = Doc::decode(&allocator, &bytes)
        .unwrap()
        .print(PrintOptions::default());
    assert_eq!(decoded, "abbc");

    let mut fragment = Vec::new();
    for start in 0u32..40 {
        fragment.push(0);
        fragment.extend(start.to_le_bytes());
        fragment.extend(200u32.to_le_bytes());
    }
    let mut bytes = document_buffer(&[&fragment], &vec![b'a'; 240]);
    assert!(matches!(
        Doc::decode(&allocator, &bytes),
        Err(super::DocumentBufferError::LimitExceeded)
    ));

    let padding = [0xff; 400];
    let record_len = padding.len() as u32;
    bytes.extend((record_len + 8).to_le_bytes());
    bytes.extend(1u32.to_le_bytes());
    bytes.extend(record_len.to_le_bytes());
    bytes.extend(padding);
    assert!(matches!(
        Doc::decode(&allocator, &bytes),
        Err(super::DocumentBufferError::LimitExceeded)
    ));

    let bytes = document_buffer(
        &[&[0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0]],
        b"ab",
    );
    let decoded = Doc::decode(&allocator, &bytes)
        .unwrap()
        .print(PrintOptions::default());
    assert_eq!(decoded, "abab");

    // Ranges with the same start must each be charged exactly once.
    let mut pair = Vec::new();
    for len in [199u32, 200] {
        pair.push(0);
        pair.extend(0u32.to_le_bytes());
        pair.extend(len.to_le_bytes());
    }
    let bytes = document_buffer(&[&pair.repeat(10)], &[b'a'; 200]);
    let document = Doc::decode(&allocator, &bytes).unwrap();
    assert_eq!(
        document.print(PrintOptions::default()).len(),
        10 * (199 + 200)
    );
}

fn doc<'a>(allocator: &'a Allocator, write: impl FnOnce(&mut Writer<'a>)) -> Doc<'a> {
    let mut writer = Writer::new(allocator);
    write(&mut writer);
    writer.finish()
}

fn deferred_group_doc(allocator: &Allocator, expanded: bool) -> Doc<'_> {
    doc(allocator, |writer| {
        let id = writer.named_group(expanded, |writer| writer.text("x"));
        writer.line_suffix(|writer| {
            writer.if_break_for(ConditionTarget::Group(id), "B");
            writer.if_flat_for(ConditionTarget::Group(id), "F");
        });
    })
}

#[test]
fn document_composition_groups() {
    let allocator = Allocator::new();
    let child_allocator = Allocator::new();
    let options = PrintOptions::default();
    let broken = deferred_group_doc(&child_allocator, true);
    let flat_bytes = deferred_group_doc(&child_allocator, false).encode();
    let flat = Doc::decode(&child_allocator, &flat_bytes).unwrap();

    let document = doc(&allocator, |writer| {
        writer.write_doc(&broken);
        writer.write_doc(&flat);
        let last = writer.named_group(false, |writer| writer.text("z"));
        writer.if_flat_for(ConditionTarget::Group(last), "F");
    });
    assert_decoded_prints(Doc { ..document }, options);
    assert_eq!(document.print(options), "xxzFBF");

    let document = doc(&allocator, |writer| {
        let first = writer.named_group(true, |writer| writer.text("p"));
        writer.write_doc(&broken);
        writer.write_doc(&flat);
        writer.write_doc(&flat);
        writer.if_break_for(ConditionTarget::Group(first), "B");
    });
    assert_decoded_prints(Doc { ..document }, options);
    assert_eq!(document.print(options), "pxxxBBFF");
}

#[test]
fn document_composition_layout() {
    let allocator = Allocator::new();
    let child_allocator = Allocator::new();
    let options = PrintOptions::default();
    let child = doc(&child_allocator, Writer::break_parent);
    let document = doc(&allocator, |writer| {
        writer.group(false, |writer| {
            writer.text("a");
            writer.line();
            writer.write_doc(&child);
            writer.text("b");
        });
    });
    assert_eq!(document.print(options), "a\nb");

    let child = doc(&child_allocator, |writer| {
        let id = writer.named_group(true, |writer| writer.text("a"));
        writer.indent_if_break(id, |writer| {
            writer.soft_line_if_break(id);
            writer.text("b");
        });
    });
    let document = doc(&allocator, |writer| {
        writer.named_group(false, |writer| writer.text("p"));
        writer.write_doc(&child);
    });
    assert_decoded_prints(Doc { ..document }, options);
    assert_eq!(document.print(options), "pa\n  b");

    // The binding and each reference can live in separate scopes.
    let child = doc(&child_allocator, |writer| {
        let id = writer.named_group(true, |writer| writer.text("a"));
        let line = record(writer, |writer| writer.soft_line_if_break(id));
        let tail = record(writer, |writer| {
            writer.indent_if_break(id, |writer| {
                writer.hard_line();
                writer.text("c");
            });
        });
        writer.write_fragment(line);
        writer.text("b");
        writer.write_fragment(tail);
    });
    let bytes = Doc { ..child }.encode();
    let decoded = Doc::decode(&child_allocator, &bytes).unwrap();
    for child in [&child, &decoded] {
        let document = doc(&allocator, |writer| {
            writer.named_group(false, |writer| writer.text("p"));
            writer.write_doc(child);
        });
        assert_decoded_prints(Doc { ..document }, options);
        assert_eq!(document.print(options), "pa\nb\n  c");
    }

    let child = doc(&child_allocator, |writer| {
        let id = writer.next_group_id();
        let contents = record(writer, |writer| writer.text("contents"));
        let state = record(writer, |writer| {
            writer.if_break_for(ConditionTarget::Group(id), "B");
            writer.if_flat_for(ConditionTarget::Group(id), "F");
        });
        writer.write_group_with_states(GroupRequest::Expanded, Some(id), contents, state, &[]);
    });
    let document = doc(&allocator, |writer| {
        let parent = writer.named_group(false, |writer| writer.text("p"));
        writer.write_doc(&child);
        writer.if_flat_for(ConditionTarget::Group(parent), "F");
    });
    assert_decoded_prints(Doc { ..document }, options);
    assert_eq!(document.print(options), "pBF");

    let child = doc(&child_allocator, |writer| {
        writer.if_break("B");
        writer.if_flat("F");
        writer.line();
    });
    let document = doc(&allocator, |writer| {
        let fragment = writer.import_doc(&child);
        writer.write_flat_fragment(fragment.try_flat().unwrap());
    });
    assert_eq!(document.print(options), "F ");
}

#[test]
fn document_interpolation() {
    let allocator = Allocator::new();
    let marker = |text: &str| {
        let at = text.find('#')?;
        Some(((at..at + 2).into(), text[at + 1..at + 2].parse().ok()?))
    };
    let guest = doc(&allocator, |w| w.text("a#0#1z")).mark_interpolations(marker);
    assert!(guest.has_interpolation_slots(2));
    let mut writer = Writer::new(&allocator);
    let left = writer.import_doc(&doc(&allocator, |w| w.text("x")));
    let right = writer.import_doc(&doc(&allocator, |w| w.text("y")));
    let body = writer.interpolate(&guest, &[left, right]).unwrap();
    writer.write_fragment(body);
    assert_eq!(writer.finish().print(PrintOptions::default()), "axyz");

    let mut writer = Writer::new(&allocator);
    let expression = doc(&allocator, |w| w.text("value"));
    let hole = writer.import_doc(&expression);
    let slot = writer.interpolation_slot(0);

    let guest = doc(&allocator, |w| {
        w.group(false, |w| {
            w.text("a");
            w.line();
            w.write_fragment(slot);
            w.line();
            w.text("z");
        });
    });
    let body = writer.interpolate(&guest, &[hole]).unwrap();
    writer.write_fragment(body);
    let result = writer.finish();
    let wide = PrintOptions {
        line_width: 9,
        ..Default::default()
    };
    let narrow = PrintOptions {
        line_width: 8,
        ..wide
    };
    assert_eq!(Doc { ..result }.print(wide), "a value z");
    assert_eq!(result.print(narrow), "a\nvalue\nz");

    let guest = doc(&allocator, |w| write_flat(w, |w| w.text("(#0)"))).mark_interpolations(marker);
    let mut writer = Writer::new(&allocator);
    let hole = record(&mut writer, |w| {
        w.text("value as");
        w.named_group(false, |w| w.indent(Writer::line));
        w.text("Target");
    });
    let body = writer.interpolate(&guest, &[hole]).unwrap();
    writer.write_fragment(body);
    let result = writer.finish();
    assert_decoded_prints(Doc { ..result }, narrow);
    assert_eq!(result.print(narrow), "(value as Target)");

    let mut writer = Writer::new(&allocator);
    let hole = writer.import_doc(&expression);
    let guest = doc(&allocator, |w| {
        w.group(true, |w| {
            w.text("a");
            w.line();
            w.text("b");
        });
        w.group(false, |w| w.write_fragment(slot));
    });
    let encoded = guest.encode();
    let decoded = Doc::decode(&allocator, &encoded).unwrap();
    let body = writer.interpolate(&decoded, &[hole]).unwrap();
    assert!(body.preferred_breaks());
    assert!(!body.has_labels());
    writer.write_fragment(body);
    assert_eq!(writer.finish().print(wide), "a\nbvalue");

    let mut writer = Writer::new(&allocator);
    let hole = writer.import_doc(&expression);
    let empty = writer.import_doc(&doc(&allocator, |_| ()));
    let guest = doc(&allocator, |w| {
        w.if_break_doc(ConditionTarget::Current, slot, slot)
    });
    assert!(writer.interpolate(&guest, &[hole]).is_some());

    let guest = doc(&allocator, |w| {
        w.if_break_doc(ConditionTarget::Current, slot, empty)
    });
    assert!(writer.interpolate(&guest, &[hole]).is_none());

    let guest = doc(&allocator, |w| {
        w.write_group_with_states(GroupRequest::Auto, None, slot, empty, &[])
    });
    assert!(writer.interpolate(&guest, &[hole]).is_none());

    let guest = doc(&allocator, |w| {
        w.write_fragment(slot);
        w.write_fragment(slot);
    });
    assert!(writer.interpolate(&guest, &[hole]).is_none());

    let guest = doc(&allocator, |w| {
        w.label(LabelId(1), |_| ());
        w.write_fragment(slot);
    });
    assert!(writer.interpolate(&guest, &[hole, hole]).is_none());

    let guest = doc(&allocator, |w| w.line_suffix(|w| w.write_fragment(slot)));
    assert!(writer.interpolate(&guest, &[hole]).is_none());

    let guest = doc(&allocator, |w| w.label(LabelId(0), |w| w.text("fallback")));
    assert!(writer.interpolate(&guest, &[hole]).is_some());

    let nested = writer.interpolation_slot(1);
    let guest = doc(&allocator, |w| {
        w.label(LabelId(0), |w| w.write_fragment(nested))
    });
    assert!(writer.interpolate(&guest, &[hole, hole]).is_none());

    let guest = doc(&allocator, |w| {
        let parent = w.named_group(true, |w| w.text("p"));
        write_flat(w, |w| {
            w.indent_if_break(parent, |w| {
                w.line();
                w.if_break_doc(ConditionTarget::Group(parent), slot, slot);
            });
            w.soft_line();
            w.text("!");
        });
    });
    let expression = doc(&allocator, |w| {
        w.text("a");
        w.hard_line();
        w.text("b");
    });
    let hole = writer.import_doc(&expression);
    let result = writer.interpolate(&guest, &[hole]).unwrap();
    writer.write_fragment(result);
    assert_eq!(writer.finish().print(PrintOptions::default()), "p a\n  b!");
}

#[test]
fn label_resolution() {
    let allocator = Allocator::new();
    let mut writer = Writer::new(&allocator);
    let group = record(&mut writer, |w| {
        w.group(false, |w| {
            w.label(LabelId(0), |w| {
                w.text("old");
                w.line();
                w.label(LabelId(1), |w| w.text("name"));
            });
            w.line();
            w.label(LabelId(2), |w| w.text("world"));
            w.text("!");
        });
    });
    let replacement = record(&mut writer, |w| w.text("hello"));
    let resolved = writer.resolve_labels(group, &[Some(replacement)]);
    writer.write_fragment(resolved);
    let doc = writer.finish().remove_lines();
    assert_eq!(doc.print(PrintOptions::default()), "hello world!");
}

#[test]
fn document_composition_metadata() {
    let allocator = Allocator::new();
    let child_allocator = Allocator::new();
    let options = PrintOptions::default();
    let child = doc(&child_allocator, |writer| {
        writer.label(super::LabelId(7), |writer| {
            writer.named_group(false, |writer| {
                writer.cursor();
                writer.text("a ");
                writer.trim();
                writer.cursor();
            });
            writer.align_text("> ", |writer| {
                writer.hard_line();
                writer.text("b");
            });
        });
    })
    .clean();
    let document = doc(&allocator, |writer| {
        writer.named_group(false, |writer| writer.text("p"));
        writer.write_doc(&child);
    });
    assert_eq!(Doc { ..document }.print(options), "pa\n> b");
    let bytes = document.encode();
    let decoded = Doc::decode(&allocator, &bytes).unwrap();
    let printed = decoded.print_with_cursor(options).unwrap();
    assert_eq!(printed.text, "pa\n> b");
    assert_eq!(printed.cursor_range, Some((1..2).into()));
}

fn imported_shared_group(allocator: &Allocator) -> Doc<'_> {
    doc(allocator, |writer| {
        let (recorded, ()) = writer
            .record_group_with_value(|writer| {
                writer.named_group(false, |writer| {
                    writer.text("a");
                    writer.line();
                    writer.text("b");
                    writer.break_parent();
                });
                Ok::<_, std::convert::Infallible>(())
            })
            .unwrap();
        let fallback = record(writer, |writer| writer.text("fallback"));
        writer.write_group_with_states(
            GroupRequest::Auto,
            None,
            recorded.grouped(),
            recorded.contents(),
            &[fallback],
        );
    })
}

#[test]
fn document_composition_shared_scopes() {
    let allocator = Allocator::new();
    let child_allocator = Allocator::new();
    let options = PrintOptions::default();
    let child = imported_shared_group(&child_allocator);
    assert_eq!(Doc { ..child }.print(options), "a\nb");
    let document = doc(&allocator, |writer| {
        writer.named_group(false, |writer| writer.text("p"));
        writer.write_doc(&child);
    });
    assert_eq!(Doc { ..document }.print(options), "pa\nb");
    assert_decoded_prints(document, options);

    let mapped = child.map_text(|s| if s == "b" { "tail".into() } else { s.into() });
    assert_eq!(Doc { ..mapped }.print(options), "a\ntail");
    assert_decoded_prints(mapped, options);
}

#[test]
fn line_options() {
    use crate::{LineMode, LineOptions};

    let allocator = Allocator::new();
    let options = PrintOptions::default();
    let literal = LineOptions {
        literal: true,
        ..LineOptions::default()
    };
    let soft_literal = LineOptions {
        mode: LineMode::Soft,
        ..literal
    };
    let soft = LineOptions {
        mode: LineMode::Soft,
        ..LineOptions::default()
    };
    let hard = LineOptions {
        mode: LineMode::Hard,
        ..LineOptions::default()
    };
    let hard_literal = LineOptions {
        mode: LineMode::Hard,
        ..literal
    };
    let print = |line, expanded| {
        let document = doc(&allocator, |writer| {
            writer.group(expanded, |writer| {
                writer.indent(|writer| {
                    writer.text("a ");
                    writer.raw_line(line);
                    writer.text("b");
                    writer.if_break("B");
                    writer.if_flat("F");
                })
            });
        });
        let bytes = document.encode();
        Doc::decode(&allocator, &bytes).unwrap().print(options)
    };
    for expanded in [false, true] {
        assert_eq!(
            print(LineOptions::default(), expanded),
            if expanded { "a\n  bB" } else { "a  bF" }
        );
        assert_eq!(
            print(soft, expanded),
            if expanded { "a\n  bB" } else { "a bF" }
        );
        assert_eq!(
            print(literal, expanded),
            if expanded { "a \nbB" } else { "a  bF" }
        );
        assert_eq!(
            print(soft_literal, expanded),
            if expanded { "a \nbB" } else { "a bF" }
        );
        assert_eq!(
            print(hard, expanded),
            if expanded { "a\n  bB" } else { "a\n  bF" }
        );
        assert_eq!(
            print(hard_literal, expanded),
            if expanded { "a \nbB" } else { "a \nbF" }
        );
    }
}

#[test]
fn trim_and_cursor_output() {
    use crate::LabelId;

    let allocator = Allocator::new();
    let options = PrintOptions {
        line_ending: LineEnding::CrLf,
        ..PrintOptions::default()
    };
    let document = doc(&allocator, |writer| {
        writer.label(LabelId(u32::MAX), |writer| {
            writer.text("😀 \t");
            writer.cursor();
            writer.trim();
            writer.literal_line();
            writer.text("中");
            writer.cursor();
        });
    });
    let bytes = document.encode();
    let result = Doc::decode(&allocator, &bytes)
        .unwrap()
        .print_with_cursor(options)
        .unwrap();
    assert_eq!(result.text, "😀\r\n中");
    assert_eq!(result.cursor_range, Some((4..9).into()));

    let result = doc(&allocator, |writer| writer.cursor())
        .print_with_cursor(options)
        .unwrap();
    assert_eq!(result.cursor_range, None);

    let document = doc(&allocator, |writer| {
        writer.cursor();
        writer.group(false, |writer| writer.text("a "));
        writer.cursor();
        writer.hard_line();
    });
    let bytes = Doc { ..document }.encode();
    let decoded = Doc::decode(&allocator, &bytes).unwrap();
    let result = decoded.print_with_cursor(options).unwrap();
    assert_eq!(result, document.print_with_cursor(options).unwrap());
    assert_eq!(result.cursor_range, Some((0..1).into()));

    let result = doc(&allocator, |writer| {
        writer.cursor();
        writer.cursor();
        writer.line_suffix(|writer| writer.cursor());
    })
    .print_with_cursor(options);
    assert_eq!(result, Err(crate::CursorError));
}

#[test]
fn range_output() {
    let allocator = Allocator::new();
    let options = PrintOptions {
        indent_style: IndentStyle::Tab,
        indent_width: crate::IndentWidth::try_from(0).unwrap(),
        line_width: 5,
        ..PrintOptions::default()
    };
    for with_trim in [false, true] {
        let document = doc(&allocator, |w| {
            if with_trim {
                w.trim();
            }
            w.group(false, |w| {
                w.text("a");
                w.line();
                w.text("b");
            });
            w.line_suffix(|w| w.text(" // end"));
        });
        let output = Doc { ..document }.print_with_line_prefix("\tx\t", "\t", options);
        assert_eq!(output, "a b // end");

        let output = document.print_with_line_prefix("xy\t", "", options);
        assert_eq!(output, "a\nb // end");
    }

    let document = doc(&allocator, |w| {
        w.cursor();
        w.text("ok");
    });
    assert_eq!(document.print_with_line_prefix("a", "", options), "ok");
}

#[test]
fn trim_during_group_measurement() {
    let allocator = Allocator::new();
    let options = PrintOptions {
        line_width: 4,
        ..PrintOptions::default()
    };
    let document = doc(&allocator, |writer| {
        writer.group(false, |writer| writer.text("a  "));
        writer.trim();
        writer.text("bc");
        writer.group(false, |writer| {
            writer.text("d ");
            writer.trim();
            writer.text("e");
            writer.if_break("B");
            writer.if_flat("F");
        });
    });
    assert_decoded_prints(Doc { ..document }, options);
    assert_eq!(document.print(options), "abcdeB");

    let document = doc(&allocator, |writer| {
        writer.group(false, |writer| {
            writer.group(false, |writer| writer.text("a  "));
            writer.trim();
            writer.text("bc");
            writer.if_flat("F");
            writer.if_break("B");
        });
    });
    assert_decoded_prints(Doc { ..document }, options);
    assert_eq!(document.print(options), "abcF");
}

fn write_group_after_trim(writer: &mut Writer<'_>, first: &'static str, last: &'static str) {
    writer.trim();
    writer.group(false, |writer| {
        writer.text(first);
        writer.soft_line();
        writer.text(last);
    });
}

#[test]
fn trimmed_indentation_columns() {
    let allocator = Allocator::new();
    let tabs = PrintOptions {
        line_width: 20,
        indent_style: IndentStyle::Tab,
        indent_width: 4.try_into().unwrap(),
        ..PrintOptions::default()
    };
    let spaces = PrintOptions {
        indent_style: IndentStyle::Space,
        ..tabs
    };
    let expected = "x\naaaaaaaaaaaaaaaab";

    let pending = doc(&allocator, |writer| {
        writer.indent(|writer| {
            writer.indent(|writer| {
                writer.text("x");
                writer.hard_line();
                write_group_after_trim(writer, "aaaaaaaaaaaaaaaa", "b");
            });
        });
    });
    assert_decoded_prints(Doc { ..pending }, tabs);
    assert_eq!(Doc { ..pending }.print(tabs), expected);
    assert_eq!(pending.print(spaces), expected);

    let emitted = doc(&allocator, |writer| {
        writer.indent(|writer| {
            writer.indent(|writer| {
                writer.text("x");
                writer.hard_line();
                writer.cursor();
                writer.text(" \t");
                writer.trim();
                writer.text("\t");
                write_group_after_trim(writer, "aaaaaaaaaaaaaaaa", "b");
                writer.cursor();
            });
        });
    });
    let bytes = Doc { ..emitted }.encode();
    let result = emitted.print_with_cursor(tabs).unwrap();
    assert_eq!(result.text, expected);
    assert_eq!(result.cursor_range, Some((2..19).into()));
    assert_eq!(
        Doc::decode(&allocator, &bytes)
            .unwrap()
            .print_with_cursor(tabs)
            .unwrap(),
        result,
    );

    let rich = doc(&allocator, |writer| {
        writer.indent(|writer| {
            writer.align_text("> \t", |writer| {
                writer.indent(|writer| {
                    writer.text("x");
                    writer.hard_line();
                    writer.text(" \t");
                    write_group_after_trim(writer, "abcdefghij", "b");
                });
            });
        });
    });
    let aligned = PrintOptions {
        line_width: 16,
        ..tabs
    };
    assert_decoded_prints(Doc { ..rich }, aligned);
    assert_eq!(Doc { ..rich }.print(aligned), "x\n\t>abcdefghijb");
    let zero = PrintOptions {
        line_width: 11,
        indent_width: 0.try_into().unwrap(),
        ..tabs
    };
    assert_eq!(rich.print(zero), "x\n\t>abcdefghij\n\t> \t\tb");

    let raw = doc(&allocator, |writer| {
        writer.text(">\t");
        write_group_after_trim(writer, "abcdefghij", "b");
    });
    let narrow = PrintOptions {
        line_width: 11,
        ..tabs
    };
    assert_eq!(raw.print(narrow), ">abcdefghij\nb");
}

#[test]
fn document_line_breaks() {
    let allocator = Allocator::new();

    let document = doc(&allocator, |writer| writer.text("a\nb"));
    assert!(!document.can_break());
    assert!(document.replace_end_of_line().can_break());

    let document = doc(&allocator, Writer::break_parent);
    assert!(!document.can_break());
    assert!(document.will_break());

    let document = doc(&allocator, |writer| writer.line_suffix(Writer::soft_line));
    assert!(document.can_break());
    assert!(!document.will_break());

    let document = doc(&allocator, |writer| {
        let broken = record(writer, Writer::line);
        let flat = record(writer, |writer| writer.text("a"));
        writer.if_break_doc(ConditionTarget::Current, broken, flat);
    });
    assert!(document.can_break());

    let document = doc(&allocator, |writer| {
        let broken = record(writer, |writer| writer.text("a"));
        let flat = record(writer, Writer::line);
        writer.if_break_doc(ConditionTarget::Current, broken, flat);
    });
    assert!(document.can_break());

    let document = doc(&allocator, |writer| {
        let contents = record(writer, |writer| writer.text("a"));
        let first = record(writer, Writer::line);
        writer.write_group_with_states(GroupRequest::Expanded, None, contents, first, &[]);
    });
    assert!(!document.can_break());
    assert!(document.will_break());

    let document = doc(&allocator, |writer| {
        let line = record(writer, Writer::line);
        writer.write_flat_fragment(line.try_flat().unwrap());
    });
    assert!(!document.can_break());
}

fn assert_logical_queries<'a>(
    allocator: &'a Allocator,
    write: impl FnOnce(&mut Writer<'a>),
    expected: (bool, bool, bool),
) {
    let mut writer = Writer::new(allocator);
    let fragment = record(&mut writer, write);
    assert_eq!(
        (
            fragment.can_break(),
            fragment.has_line_breaks(),
            fragment.will_break()
        ),
        expected
    );

    writer.write_fragment(fragment);
    let document = writer.finish();
    assert_eq!(
        (
            document.can_break(),
            document.has_line_breaks(),
            document.will_break()
        ),
        expected
    );

    let encoded = document.encode();
    let decoded = Doc::decode(allocator, &encoded).unwrap();
    assert_eq!(
        (
            decoded.can_break(),
            decoded.has_line_breaks(),
            decoded.will_break()
        ),
        expected
    );
}

#[test]
fn logical_query_views() {
    let allocator = Allocator::new();
    assert_logical_queries(
        &allocator,
        |writer| writer.text("a\nb"),
        (false, true, false),
    );

    assert_logical_queries(
        &allocator,
        Writer::hard_line_without_break_parent,
        (true, true, true),
    );

    assert_logical_queries(&allocator, Writer::break_parent, (false, false, true));

    assert_logical_queries(
        &allocator,
        |writer| writer.group(true, |writer| writer.text("a")),
        (false, false, true),
    );

    assert_logical_queries(
        &allocator,
        |writer| {
            let conditional = record(writer, |writer| writer.if_break("a\nb"));
            writer.write_flat_fragment(conditional.try_flat().unwrap());
        },
        (false, false, false),
    );

    assert_logical_queries(
        &allocator,
        |writer| {
            let contents = record(writer, |writer| writer.text("a"));
            let state = record(writer, Writer::hard_line);
            writer.write_group_with_states(GroupRequest::Auto, None, contents, state, &[]);
        },
        (false, false, false),
    );

    assert_logical_queries(
        &allocator,
        |writer| {
            let mut shared = record(writer, |writer| {
                writer.named_group(false, |writer| writer.text("a"));
            });
            for _ in 0..2 {
                shared = record(writer, |writer| {
                    writer.write_fragment(shared);
                    writer.write_fragment(shared);
                });
            }
            writer.write_fragment(shared);
        },
        (false, false, false),
    );
}

#[test]
fn logical_breaks_and_line_removal() {
    let allocator = Allocator::new();
    let options = PrintOptions::default();
    let document = doc(&allocator, |writer| {
        writer.text("a\nb");
        writer.line();
    });
    assert!(!document.will_break());

    let document = doc(&allocator, |writer| {
        let id = writer.named_group(true, |writer| {
            writer.text("a");
            writer.line();
            writer.soft_line();
            writer.text("b");
        });
        writer.if_break_for(ConditionTarget::Group(id), " broken");
        writer.if_flat_for(ConditionTarget::Group(id), " flat");
        writer.hard_line_without_break_parent();
        writer.text("c");
    });
    assert!(document.will_break());
    let removed = document.remove_lines();
    assert!(removed.will_break());
    let bytes = removed.encode();
    let printed = Doc::decode(&allocator, &bytes).unwrap().print(options);
    assert_eq!(printed, "a b flat\nc");

    let document = doc(&allocator, |writer| {
        let (primary, ()) = writer
            .record_with_value(|writer| {
                writer.text("primary");
                Ok::<_, std::convert::Infallible>(())
            })
            .unwrap();
        let (expanded, ()) = writer
            .record_with_value(|writer| {
                writer.hard_line();
                Ok::<_, std::convert::Infallible>(())
            })
            .unwrap();
        writer.write_group_with_states(GroupRequest::Auto, None, primary, primary, &[expanded]);
    });
    assert!(!document.will_break());
}

#[test]
fn unwrap_fragments() {
    let allocator = Allocator::new();
    let options = PrintOptions::default();
    let empty = doc(&allocator, |_| ());
    assert!(empty.unwrapped().is_empty());

    let boundary = |writer: &mut Writer<'_>| {
        writer.indent(|writer| {
            writer.line_suffix_boundary();
            writer.text("b");
        });
    };
    let suffix = |writer: &mut Writer<'_>| {
        writer.text("a");
        writer.line_suffix(|writer| writer.text(" // note"));
    };

    let direct = doc(&allocator, |writer| {
        suffix(writer);
        boundary(writer);
    });
    let expected = direct.unwrapped().print(options);
    assert_eq!(expected, "a // note\n  b");

    let recorded = doc(&allocator, |writer| {
        suffix(writer);
        let fragment = record(writer, boundary);
        writer.write_fragment(fragment);
    });
    assert_eq!(recorded.unwrapped().print(options), expected);

    let bytes = doc(&allocator, boundary).encode();
    let nested = Doc::decode(&allocator, &bytes).unwrap().unwrapped();
    let imported = doc(&allocator, |writer| {
        suffix(writer);
        writer.write_doc(&nested);
    });
    assert_eq!(imported.print(options), expected);
}

#[test]
fn transform_layout_alternatives() {
    let allocator = Allocator::new();
    let narrow = PrintOptions {
        line_width: 1,
        ..PrintOptions::default()
    };
    let document = doc(&allocator, |writer| {
        let primary = record(writer, |writer| {
            writer.group(true, |writer| {
                writer.text("a");
                writer.line();
                let words = record(writer, |writer| {
                    writer.text("b");
                    writer.line();
                    writer.text("c");
                });
                writer.write_fragment(words);
            });
        });
        let fallback = record(writer, |writer| writer.text("fallback"));
        writer.write_alternatives(&[primary], fallback);
    });
    let unwrapped = document.unwrapped();
    assert_decoded_prints(Doc { ..unwrapped }, narrow);
    assert_eq!(unwrapped.print(narrow), "a\nb c");

    let document = doc(&allocator, |writer| {
        writer.indent(|writer| {
            writer.mark_as_root(|writer| {
                let primary = record(writer, |writer| writer.text("wide"));
                let fallback = record(writer, |writer| {
                    writer.text("a");
                    writer.hard_line();
                    writer.hard_line();
                    writer.text("b");
                });
                writer.write_alternatives(&[primary], fallback);
            });
        });
    });
    assert!(!document.matches_blank_lines([false, true, false].into_iter()));
    let preserved = document.preserve_blank_indent();
    assert_decoded_prints(Doc { ..preserved }, narrow);
    assert_eq!(preserved.print(narrow), "a\n  \n  b");

    let document = doc(&allocator, |writer| {
        writer.text("first");
        writer.line();
        writer.text("second");
        writer.if_break(",");
        writer.if_flat(".");
        writer.hard_line();
        writer.hard_line();
        writer.text("last");
    });
    assert!(document.matches_blank_lines([false, true, false].into_iter()));
    assert!(!document.matches_blank_lines([false, false, true].into_iter()));

    let document = doc(&allocator, |writer| {
        writer.text("first");
        writer.hard_line();
        writer.if_break("conditional");
        writer.hard_line();
        writer.text("last");
    });
    assert!(!document.matches_blank_lines([false, true, false].into_iter()));

    let document = doc(&allocator, |writer| {
        writer.text("first");
        writer.if_flat("\n");
        writer.hard_line();
        writer.text("last");
    });
    assert!(!document.matches_blank_lines([false, false].into_iter()));
}

#[test]
fn inline_projection_keeps_named_group_bindings() {
    let allocator = Allocator::new();
    let document = doc(&allocator, |writer| {
        let primary = record(writer, |writer| {
            writer.text("first");
            writer.line();
            writer.text("second");
            writer.hard_line_without_break_parent();
            writer.text("third");
        });
        let fallback = record(writer, |writer| writer.text("fallback"));
        let id = writer.next_group_id();
        let group = record(writer, |writer| {
            writer.write_group_with_states(GroupRequest::Auto, Some(id), primary, fallback, &[]);
        });
        writer.write_inline_fragment(group);
        writer.if_break_for(ConditionTarget::Group(id), "!");
    });
    let options = PrintOptions {
        line_width: 4,
        ..PrintOptions::default()
    };
    let bytes = document.encode();
    let decoded = Doc::decode(&allocator, &bytes).unwrap();
    assert_eq!(decoded.print(options), "first second\nthird!");
}

#[test]
fn replace_end_of_line_and_group_identity() {
    let allocator = Allocator::new();
    let replacement_allocator = Allocator::new();
    let options = PrintOptions::default();

    let document = doc(&allocator, |writer| {
        writer.group(false, |writer| {
            writer.text("a \nb");
            writer.if_break("B");
        })
    });
    let replaced = document.replace_end_of_line();
    assert!(replaced.will_break());
    assert_eq!(replaced.print(options), "a \nbB");

    let document = doc(&allocator, |writer| {
        let id = writer.named_group(true, |writer| writer.text("a\nb\nc"));
        writer.if_break_for(ConditionTarget::Group(id), "B");
    });
    let replacement = doc(&replacement_allocator, |writer| {
        let id = writer.named_group(false, |writer| writer.text("/\n/"));
        writer.if_flat_for(ConditionTarget::Group(id), "F");
    });
    let replaced = document.replace_end_of_line_with(replacement);
    let bytes = replaced.encode();
    assert_eq!(
        Doc::decode(&allocator, &bytes).unwrap().print(options),
        "a/\n/Fb/\n/FcB"
    );

    let document = doc(&allocator, |writer| {
        writer.group(false, |writer| {
            writer.text("a\nb");
            writer.if_break("B");
        })
    });
    let replacement = doc(&replacement_allocator, Writer::hard_line);
    let result = document
        .replace_end_of_line_with(replacement)
        .print(options);
    assert_eq!(result, "a\nbB");
}

#[test]
fn replace_end_of_line_label_data() {
    fn assert_records(document: Doc<'_>, records: &[&[u8]]) {
        let encoded = Doc { ..document }.encode();
        let expected = document.encode_with_label_data(records).unwrap();
        assert_eq!(encoded, expected);
    }

    let allocator = Allocator::new();
    let source_records: &[&[u8]] = &[b"source"];
    let replacement_records: &[&[u8]] = &[b"replacement"];
    let labeled = |text: &'static str, records: &[&[u8]]| {
        doc(&allocator, |writer| {
            writer.label(LabelId(0), |w| w.text(text))
        })
        .encode_with_label_data(records)
        .unwrap()
    };
    let source = labeled("a\nb", source_records);
    let document = Doc::decode(&allocator, &source).unwrap();
    let replacement = labeled("/", replacement_records);
    let replacement = Doc::decode(&allocator, &replacement).unwrap();

    let separator = doc(&allocator, |writer| writer.text("/"));
    let replaced = Doc { ..document }.replace_end_of_line_with(separator);
    assert_eq!(Doc { ..replaced }.print(PrintOptions::default()), "a/b");
    assert_records(replaced, source_records);

    let plain = doc(&allocator, |writer| writer.text("a\nb"));
    let replaced = plain.replace_end_of_line_with(Doc { ..replacement });
    assert_records(replaced, replacement_records);

    let replaced = Doc { ..document }.replace_end_of_line_with(replacement);
    assert_records(replaced, &[]);

    let shared = labeled("/", source_records);
    let shared = Doc::decode(&allocator, &shared).unwrap();
    let replaced = Doc { ..document }.replace_end_of_line_with(shared);
    assert_records(replaced, source_records);

    let separator = doc(&allocator, |writer| {
        let primary = record(writer, |writer| writer.text("/"));
        let dormant = record(writer, |writer| writer.label(LabelId(7), |_| ()));
        writer.write_group_with_states(GroupRequest::Auto, None, primary, dormant, &[primary]);
    });
    let encoded = document.replace_end_of_line_with(separator).encode();
    assert!(Doc::decode(&allocator, &encoded).is_ok());
}

#[test]
fn clean_sequences_and_wrappers() {
    let allocator = Allocator::new();
    let options = PrintOptions {
        line_width: 4,
        ..PrintOptions::default()
    };
    let document = doc(&allocator, |writer| {
        let (part, ()) = writer
            .record_with_value(|writer| {
                writer.text("👩");
                writer.text("\u{200d}");
                Ok::<_, std::convert::Infallible>(())
            })
            .unwrap();
        writer.group(false, |writer| {
            writer.write_fragment(part);
            writer.text("💻");
            writer.indent(|_| ());
            writer.line();
            writer.text("x");
        });
    });
    let cleaned = document.clean();
    let bytes = cleaned.encode();
    assert_eq!(
        Doc::decode(&allocator, &bytes).unwrap().print(options),
        "👩‍💻 x"
    );

    let document = doc(&allocator, |writer| {
        writer.text("👩");
        writer.fill(|writer| writer.fill_entry(|writer| writer.text("\u{200d}💻")));
        writer.text("x");
    });
    assert_eq!(document.clean().print(options), "👩‍💻x");

    let document = doc(&allocator, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| writer.text("ab"));
            writer.fill_entry(Writer::line);
            writer.fill_entry(|writer| writer.text("cd"));
        });
    });
    let bytes = document.clean().encode();
    assert_eq!(
        Doc::decode(&allocator, &bytes).unwrap().print(options),
        "ab\ncd"
    );
}

#[test]
fn clean_fill_modes() {
    let allocator = Allocator::new();
    let options = PrintOptions::default();
    let document = doc(&allocator, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| {
                writer.if_break("B");
                writer.if_flat("F");
            });
        });
    });
    assert_eq!(Doc { ..document }.print(options), "F");
    assert_eq!(Doc { ..document }.clean().print(options), "F");
    assert_eq!(document.strip_trailing_hardline().print(options), "F");

    let document = doc(&allocator, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| {
                writer.text("a");
                writer.line();
                writer.text("b");
            });
        });
    });
    assert_eq!(Doc { ..document }.print(options), "a b");
    assert_eq!(Doc { ..document }.clean().print(options), "a b");
    assert_eq!(document.strip_trailing_hardline().print(options), "a b");
}

#[test]
fn clean_line_suffixes() {
    let allocator = Allocator::new();
    let options = PrintOptions::default();
    let document = || {
        doc(&allocator, |writer| {
            writer.text("a");
            writer.line_suffix(|_| ());
            writer.line_suffix_boundary();
            writer.text("b");
        })
    };
    assert_eq!(document().print(options), "a\nb");
    assert_eq!(document().clean().print(options), "a\nb");
    assert_eq!(document().strip_trailing_hardline().print(options), "a\nb");

    let suffix = doc(&allocator, |writer| {
        writer.line_suffix(|writer| writer.indent(|_| ()))
    });
    let suffix = suffix.clean().clean();
    let document = doc(&allocator, |writer| {
        writer.text("a");
        writer.write_doc(&suffix);
        writer.line_suffix_boundary();
        writer.text("b");
    });
    assert_eq!(document.print(options), "a\nb");
}

#[test]
fn strip_trailing_hardline_in_logical_scopes() {
    let allocator = Allocator::new();
    let options = PrintOptions::default();
    let document = doc(&allocator, |writer| {
        writer.text("a");
        writer.hard_line();
        writer.literal_line();
    });
    assert_eq!(document.strip_trailing_hardline().print(options), "a");

    let document = doc(&allocator, |writer| {
        writer.text("a");
        writer.hard_line();
        writer.text("\r\n");
    });
    assert_eq!(document.strip_trailing_hardline().print(options), "a\n");

    let document = doc(&allocator, |writer| {
        writer.text("a");
        writer.indent(|writer| writer.hard_line_without_break_parent());
    });
    assert_eq!(document.strip_trailing_hardline().print(options), "a\n  ");

    let document = doc(&allocator, |writer| {
        writer.text("a");
        writer.label(crate::LabelId(0), |writer| writer.hard_line());
    });
    assert_eq!(document.strip_trailing_hardline().print(options), "a");

    let document = doc(&allocator, |writer| {
        writer.text("a");
        writer.align(2, |writer| writer.hard_line());
    });
    assert_eq!(document.strip_trailing_hardline().print(options), "a\n  ");

    let document = doc(&allocator, |writer| {
        let (fragment, ()) = writer
            .record_with_value(|writer| {
                writer.trim();
                writer.line();
                Ok::<_, std::convert::Infallible>(())
            })
            .unwrap();
        writer.text("a");
        writer.write_fragment(fragment);
        writer.break_parent();
        writer.hard_line();
    });
    assert_eq!(document.strip_trailing_hardline().print(options), "a");

    let document = doc(&allocator, |writer| {
        writer.fill(|writer| {
            writer.fill_entry(|writer| writer.text("a"));
            writer.fill_entry(Writer::line);
            writer.fill_entry(Writer::break_parent);
        });
    });
    assert_eq!(document.strip_trailing_hardline().print(options), "a");
}
