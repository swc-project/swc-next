//! Shared layout of experimental JavaScript ternaries and TypeScript conditional types.

use super::line_layout::{FlatSeparator, LineConstraint};
use crate::document::{ConditionTarget, GroupId, GroupRequest, GroupScope, Writer, record};
use crate::{FormatError, FormatOptions, IndentStyle};

pub(super) struct TernaryLayout {
    pub chain: bool,
    pub nested_alternate: bool,
    pub break_consequent: bool,
    pub force_break: bool,
    pub group_head: bool,
    pub parenthesize_alternate: bool,
    pub jsx: bool,
}

pub(super) enum TernaryBranch {
    Consequent {
        test: (GroupId, GroupScope),
        head: Option<GroupScope>,
        chain: bool,
        break_consequent: bool,
    },
    Alternate {
        head: Option<GroupId>,
        chain: bool,
        nested: bool,
        parenthesize: bool,
        jsx: bool,
    },
}

impl TernaryLayout {
    /// The test group ends after `?`. The optional head group ends after
    /// the consequent and controls the colon and the alternate's parentheses.
    pub(super) fn begin(self, writer: &mut Writer<'_>) -> (TernaryBranch, TernaryBranch) {
        if self.force_break {
            writer.break_parent();
        }
        let head_id = self.group_head.then(|| writer.next_group_id());
        let head = head_id.map(|id| writer.begin_group(GroupRequest::Auto, Some(id)));
        let id = writer.next_group_id();
        let test = (id, writer.begin_group(GroupRequest::Auto, Some(id)));
        (
            TernaryBranch::Consequent {
                test,
                head,
                chain: self.chain,
                break_consequent: self.break_consequent,
            },
            TernaryBranch::Alternate {
                head: head_id,
                chain: self.chain,
                nested: self.nested_alternate,
                parenthesize: self.parenthesize_alternate,
                jsx: self.jsx,
            },
        )
    }
}

pub(super) fn parentheses_on_break<'a, T>(
    writer: &mut Writer<'a>,
    print: impl FnOnce(&mut Writer<'a>) -> T,
) -> T {
    writer.if_break("(");
    let result = writer.indent(|writer| {
        writer.soft_line();
        print(writer)
    });
    writer.soft_line();
    writer.if_break(")");
    result
}

impl TernaryBranch {
    pub(super) fn operator(&self, gap: LineConstraint, writer: &mut Writer<'_>) {
        match *self {
            Self::Consequent { .. } => {
                gap.write(writer, FlatSeparator::Space, Writer::space);
                writer.text("?");
            }
            Self::Alternate {
                head,
                nested,
                parenthesize,
                ..
            } => {
                gap.write(writer, FlatSeparator::Space, |writer| {
                    if nested {
                        writer.hard_line();
                    } else if let Some(id) = head.filter(|_| parenthesize) {
                        let line = record(writer, Writer::line);
                        let space = record(writer, Writer::space);
                        writer.if_break_doc(ConditionTarget::Group(id), line, space);
                    } else {
                        writer.line();
                    }
                });
                writer.text(":");
            }
        }
    }

    pub(super) fn value<'a, T>(
        self,
        gap: Option<LineConstraint>,
        options: FormatOptions,
        writer: &mut Writer<'a>,
        print: impl FnOnce(&mut Writer<'a>) -> Result<T, FormatError>,
    ) -> Result<T, FormatError> {
        match self {
            Self::Consequent {
                test: (test_id, test_scope),
                head,
                chain,
                break_consequent,
            } => {
                writer.end_group(test_scope);
                let content = |writer: &mut Writer<'a>| {
                    writer.indent(|writer| {
                        if let Some(gap) = gap {
                            gap.write(writer, FlatSeparator::Space, |writer| {
                                if break_consequent {
                                    writer.hard_line();
                                } else {
                                    writer.line();
                                }
                            });
                        }
                        print(writer)
                    })
                };
                let result = if head.is_some() && !chain {
                    let (body, result) = writer.record_with_value(content)?;
                    let grouped = writer.group_fragment(false, body);
                    writer.if_break_doc(ConditionTarget::Group(test_id), body, grouped);
                    result
                } else {
                    content(writer)?
                };
                if let Some(scope) = head {
                    writer.end_group(scope);
                }
                Ok(result)
            }
            Self::Alternate {
                head,
                chain,
                nested,
                parenthesize,
                jsx,
            } => {
                if let Some(gap) = gap {
                    gap.write(writer, FlatSeparator::Space, |writer| {
                        if nested {
                            writer.space();
                        } else {
                            alternate_spacing(writer, options, head, chain || parenthesize);
                        }
                    });
                }
                if nested {
                    return print(writer);
                }
                writer.group(false, |writer| {
                    let result = writer.indent(|writer| {
                        if let Some(id) = head.filter(|_| parenthesize) {
                            let (body, result) = writer.record_with_value(print)?;
                            let wrapped = record(writer, |writer| {
                                writer.dedent(|writer| {
                                    parentheses_on_break(writer, |writer| {
                                        writer.write_fragment(body)
                                    })
                                })
                            });
                            writer.if_break_doc(ConditionTarget::Group(id), body, wrapped);
                            Ok(result)
                        } else {
                            print(writer)
                        }
                    })?;
                    if jsx && !parenthesize {
                        writer.soft_line();
                    }
                    Ok(result)
                })
            }
        }
    }
}

/// A leading colon occupies the first column of one indent. Compact heads can
/// keep the alternate on their line even when a surrounding ternary breaks.
fn alternate_spacing(
    writer: &mut Writer<'_>,
    options: FormatOptions,
    head: Option<GroupId>,
    compact_head: bool,
) {
    if options.indent_style == IndentStyle::Space && options.indent_width.value() <= 2 {
        writer.space();
        return;
    }
    let padding = record(writer, |writer| match options.indent_style {
        IndentStyle::Tab => writer.text("\t"),
        IndentStyle::Space => {
            writer.text(" ".repeat(usize::from(options.indent_width.value()) - 1))
        }
    });
    let space = record(writer, Writer::space);
    let Some(head) = head else {
        writer.if_break_doc(ConditionTarget::Current, padding, space);
        return;
    };
    let flat_head = if compact_head {
        space
    } else {
        record(writer, |writer| {
            writer.if_break_doc(ConditionTarget::Current, padding, space)
        })
    };
    writer.if_break_doc(ConditionTarget::Group(head), padding, flat_head);
}
