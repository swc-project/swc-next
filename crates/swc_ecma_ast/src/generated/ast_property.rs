#![allow(
    unused,
    clippy::useless_conversion,
    clippy::identity_op,
    clippy::erasing_op,
    clippy::let_and_return
)]
use crate::*;
use swc_next_allocator::Idx;
impl<B> Program<B> {
    #[inline]
    pub fn hashbang<'a>(self, ast: &Ast<'a, B>) -> Option<Hashbang<B>> {
        let raw = unsafe { ast.nodes.data_unchecked(self.0.into_raw()).program.hashbang };
        (raw != u32::MAX).then(|| Hashbang(NodeId::new(raw)))
    }
    #[inline]
    pub fn directives<'a>(self, ast: &Ast<'a, B>) -> SubRange<Directive<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .program
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> SubRange<Stmt<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .program
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_hashbang<'a>(self, ast: &mut Ast<'a, B>, hashbang: Option<Hashbang<B>>) {
        let field_val: u32 = hashbang.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .program
                .hashbang = field_val;
        }
    }
    #[inline]
    pub fn set_directives<'a>(self, ast: &mut Ast<'a, B>, directives: SubRange<Directive<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .program
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (directives).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: SubRange<Stmt<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .program
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (body).rebrand(),
                },
            );
        }
    }
}
impl<B> Super<B> {}
impl<B> ThisExpression<B> {}
impl<B> StringLiteral<B> {
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> AstWtf8<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .string_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).wtf8.rebrand() }
    }
    #[inline]
    pub fn raw<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .string_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).utf8.rebrand() }
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: AstWtf8<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .string_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    wtf8: (value).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_raw<'a>(self, ast: &mut Ast<'a, B>, raw: AstUtf8<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .string_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    utf8: (raw).rebrand(),
                },
            );
        }
    }
}
impl<B> NumericLiteral<B> {
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> f64 {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .numeric_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let units = (ast.read_extra_data(offset)).units;
                f64::from_bits(u64::from(units[0].word) | (u64::from(units[1].word) << 32))
            }
        }
    }
    #[inline]
    pub fn raw<'a>(self, ast: &Ast<'a, B>) -> Option<AstUtf8<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .numeric_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let value = (ast.read_extra_data(offset)).utf8;
                (value.start != u32::MAX || value.end != 0).then(|| value.rebrand())
            }
        }
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: f64) {
        let field_value = ExtraData {
            units: {
                let bits = (value).to_bits();
                [
                    ExtraDataUnit { word: bits as u32 },
                    ExtraDataUnit {
                        word: (bits >> 32) as u32,
                    },
                ]
            },
        };
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .numeric_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        let previous = unsafe { ast.read_extra_data(offset) };
        if unsafe { previous.units }.map(ExtraDataUnit::raw)
            == unsafe { field_value.units }.map(ExtraDataUnit::raw)
        {
            return;
        }
        unsafe {
            ast.write_extra_data(offset, field_value);
        };
        self.set_raw(ast, None);
    }
    #[inline]
    pub fn set_raw<'a>(self, ast: &mut Ast<'a, B>, raw: Option<AstUtf8<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .numeric_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    utf8: (raw).map_or(crate::AstUtf8::new(u32::MAX, 0), AstUtf8::rebrand),
                },
            );
        }
    }
}
impl<B> BigIntLiteral<B> {
    #[inline]
    pub fn raw<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .big_int_literal
                .raw
        })
        .rebrand()
    }
    #[inline]
    pub fn set_raw<'a>(self, ast: &mut Ast<'a, B>, raw: AstUtf8<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .big_int_literal
                .raw = (raw).rebrand();
        }
    }
}
impl<B> BooleanLiteral<B> {
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | value as u8;
    }
}
impl<B> NullLiteral<B> {}
impl<B> RegExpLiteral<B> {
    #[inline]
    pub fn pattern<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .reg_exp_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).utf8.rebrand() }
    }
    #[inline]
    pub fn flags<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .reg_exp_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).utf8.rebrand() }
    }
    #[inline]
    pub fn set_pattern<'a>(self, ast: &mut Ast<'a, B>, pattern: AstUtf8<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .reg_exp_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    utf8: (pattern).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_flags<'a>(self, ast: &mut Ast<'a, B>, flags: AstUtf8<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .reg_exp_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    utf8: (flags).rebrand(),
                },
            );
        }
    }
}
impl<B> TemplateLiteral<B> {
    #[inline]
    pub fn quasis<'a>(self, ast: &Ast<'a, B>) -> SubRange<TemplateElement<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .template_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn expressions<'a>(self, ast: &Ast<'a, B>) -> SubRange<Expr<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .template_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_quasis<'a>(self, ast: &mut Ast<'a, B>, quasis: SubRange<TemplateElement<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .template_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (quasis).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_expressions<'a>(self, ast: &mut Ast<'a, B>, expressions: SubRange<Expr<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .template_literal
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (expressions).rebrand(),
                },
            );
        }
    }
}
impl<B> TemplateElement<B> {
    #[inline]
    pub fn tail<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn is_cooked_undefined<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn cooked<'a>(self, ast: &Ast<'a, B>) -> AstWtf8<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .template_element
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).wtf8.rebrand() }
    }
    #[inline]
    pub fn raw<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .template_element
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).utf8.rebrand() }
    }
    #[inline]
    pub fn set_tail<'a>(self, ast: &mut Ast<'a, B>, tail: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | tail as u8;
    }
    #[inline]
    pub fn set_is_cooked_undefined<'a>(self, ast: &mut Ast<'a, B>, is_cooked_undefined: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (is_cooked_undefined as u8) << 1u8;
    }
    #[inline]
    pub fn set_cooked<'a>(self, ast: &mut Ast<'a, B>, cooked: AstWtf8<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .template_element
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    wtf8: (cooked).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_raw<'a>(self, ast: &mut Ast<'a, B>, raw: AstUtf8<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .template_element
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    utf8: (raw).rebrand(),
                },
            );
        }
    }
}
impl<B> IdentifierReference<B> {
    #[inline]
    pub fn name<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .identifier_reference
                .name
        })
        .rebrand()
    }
    #[inline]
    pub fn set_name<'a>(self, ast: &mut Ast<'a, B>, name: AstUtf8<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .identifier_reference
                .name = (name).rebrand();
        }
    }
}
impl<B> PrivateIdentifier<B> {
    #[inline]
    pub fn name<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .private_identifier
                .name
        })
        .rebrand()
    }
    #[inline]
    pub fn set_name<'a>(self, ast: &mut Ast<'a, B>, name: AstUtf8<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .private_identifier
                .name = (name).rebrand();
        }
    }
}
impl<B> BindingIdentifier<B> {
    #[inline]
    pub fn name<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .binding_identifier
                .name
        })
        .rebrand()
    }
    #[inline]
    pub fn set_name<'a>(self, ast: &mut Ast<'a, B>, name: AstUtf8<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .binding_identifier
                .name = (name).rebrand();
        }
    }
}
impl<B> IdentifierName<B> {
    #[inline]
    pub fn name<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .identifier_name
                .name
        })
        .rebrand()
    }
    #[inline]
    pub fn set_name<'a>(self, ast: &mut Ast<'a, B>, name: AstUtf8<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .identifier_name
                .name = (name).rebrand();
        }
    }
}
impl<B> LabelIdentifier<B> {
    #[inline]
    pub fn name<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .label_identifier
                .name
        })
        .rebrand()
    }
    #[inline]
    pub fn set_name<'a>(self, ast: &mut Ast<'a, B>, name: AstUtf8<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .label_identifier
                .name = (name).rebrand();
        }
    }
}
impl<B> AssignmentPattern<B> {
    #[inline]
    pub fn left<'a>(self, ast: &Ast<'a, B>) -> BindingPattern<B> {
        BindingPattern(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .assignment_pattern
                    .left
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn right<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .assignment_pattern
                    .right
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_left<'a>(self, ast: &mut Ast<'a, B>, left: BindingPattern<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .assignment_pattern
                .left = BindingPattern((left).0.into_raw());
        }
    }
    #[inline]
    pub fn set_right<'a>(self, ast: &mut Ast<'a, B>, right: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .assignment_pattern
                .right = Expr((right).0.into_raw());
        }
    }
}
impl<B> BindingRestElement<B> {
    #[inline]
    pub fn argument<'a>(self, ast: &Ast<'a, B>) -> BindingPattern<B> {
        BindingPattern(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .binding_rest_element
                    .argument
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_argument<'a>(self, ast: &mut Ast<'a, B>, argument: BindingPattern<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .binding_rest_element
                .argument = BindingPattern((argument).0.into_raw());
        }
    }
}
impl<B> ArrayPattern<B> {
    #[inline]
    pub fn rest<'a>(self, ast: &Ast<'a, B>) -> Option<BindingRestElement<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .array_pattern
                .rest
        };
        (raw != u32::MAX).then(|| BindingRestElement(NodeId::new(raw)))
    }
    #[inline]
    pub fn elements<'a>(self, ast: &Ast<'a, B>) -> SubRange<Option<BindingPattern<B>>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .array_pattern
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_rest<'a>(self, ast: &mut Ast<'a, B>, rest: Option<BindingRestElement<B>>) {
        let field_val: u32 = rest.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .array_pattern
                .rest = field_val;
        }
    }
    #[inline]
    pub fn set_elements<'a>(
        self,
        ast: &mut Ast<'a, B>,
        elements: SubRange<Option<BindingPattern<B>>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .array_pattern
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (elements).rebrand(),
                },
            );
        }
    }
}
impl<B> ObjectPattern<B> {
    #[inline]
    pub fn rest<'a>(self, ast: &Ast<'a, B>) -> Option<BindingRestElement<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .object_pattern
                .rest
        };
        (raw != u32::MAX).then(|| BindingRestElement(NodeId::new(raw)))
    }
    #[inline]
    pub fn properties<'a>(self, ast: &Ast<'a, B>) -> SubRange<BindingProperty<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .object_pattern
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_rest<'a>(self, ast: &mut Ast<'a, B>, rest: Option<BindingRestElement<B>>) {
        let field_val: u32 = rest.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .object_pattern
                .rest = field_val;
        }
    }
    #[inline]
    pub fn set_properties<'a>(
        self,
        ast: &mut Ast<'a, B>,
        properties: SubRange<BindingProperty<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .object_pattern
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (properties).rebrand(),
                },
            );
        }
    }
}
impl<B> BindingProperty<B> {
    #[inline]
    pub fn shorthand<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn computed<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn key<'a>(self, ast: &Ast<'a, B>) -> PropertyKey<B> {
        PropertyKey(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .binding_property
                    .key
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> BindingPattern<B> {
        BindingPattern(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .binding_property
                    .value
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_shorthand<'a>(self, ast: &mut Ast<'a, B>, shorthand: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | shorthand as u8;
    }
    #[inline]
    pub fn set_computed<'a>(self, ast: &mut Ast<'a, B>, computed: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (computed as u8) << 1u8;
    }
    #[inline]
    pub fn set_key<'a>(self, ast: &mut Ast<'a, B>, key: PropertyKey<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .binding_property
                .key = PropertyKey((key).0.into_raw());
        }
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: BindingPattern<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .binding_property
                .value = BindingPattern((value).0.into_raw());
        }
    }
}
impl<B> BinaryExpression<B> {
    #[inline]
    pub fn operator<'a>(self, ast: &Ast<'a, B>) -> BinaryOperator {
        unsafe {
            std::mem::transmute::<u8, BinaryOperator>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 31u8,
            )
        }
    }
    #[inline]
    pub fn left<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .binary_expression
                    .left
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn right<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .binary_expression
                    .right
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_operator<'a>(self, ast: &mut Ast<'a, B>, operator: BinaryOperator) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 224u8) | operator as u8;
    }
    #[inline]
    pub fn set_left<'a>(self, ast: &mut Ast<'a, B>, left: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .binary_expression
                .left = Expr((left).0.into_raw());
        }
    }
    #[inline]
    pub fn set_right<'a>(self, ast: &mut Ast<'a, B>, right: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .binary_expression
                .right = Expr((right).0.into_raw());
        }
    }
}
impl<B> LogicalExpression<B> {
    #[inline]
    pub fn operator<'a>(self, ast: &Ast<'a, B>) -> LogicalOperator {
        unsafe {
            std::mem::transmute::<u8, LogicalOperator>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 3u8,
            )
        }
    }
    #[inline]
    pub fn left<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .logical_expression
                    .left
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn right<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .logical_expression
                    .right
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_operator<'a>(self, ast: &mut Ast<'a, B>, operator: LogicalOperator) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 252u8) | operator as u8;
    }
    #[inline]
    pub fn set_left<'a>(self, ast: &mut Ast<'a, B>, left: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .logical_expression
                .left = Expr((left).0.into_raw());
        }
    }
    #[inline]
    pub fn set_right<'a>(self, ast: &mut Ast<'a, B>, right: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .logical_expression
                .right = Expr((right).0.into_raw());
        }
    }
}
impl<B> ConditionalExpression<B> {
    #[inline]
    pub fn test<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .conditional_expression
                    .test
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn consequent<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .conditional_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            Expr(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn alternate<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .conditional_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            Expr(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_test<'a>(self, ast: &mut Ast<'a, B>, test: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .conditional_expression
                .test = Expr((test).0.into_raw());
        }
    }
    #[inline]
    pub fn set_consequent<'a>(self, ast: &mut Ast<'a, B>, consequent: Expr<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .conditional_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (consequent).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_alternate<'a>(self, ast: &mut Ast<'a, B>, alternate: Expr<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .conditional_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (alternate).node_id().into_raw(),
            };
        }
    }
}
impl<B> UnaryExpression<B> {
    #[inline]
    pub fn operator<'a>(self, ast: &Ast<'a, B>) -> UnaryOperator {
        unsafe {
            std::mem::transmute::<u8, UnaryOperator>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 7u8,
            )
        }
    }
    #[inline]
    pub fn argument<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .unary_expression
                    .argument
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_operator<'a>(self, ast: &mut Ast<'a, B>, operator: UnaryOperator) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 248u8) | operator as u8;
    }
    #[inline]
    pub fn set_argument<'a>(self, ast: &mut Ast<'a, B>, argument: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .unary_expression
                .argument = Expr((argument).0.into_raw());
        }
    }
}
impl<B> UpdateExpression<B> {
    #[inline]
    pub fn operator<'a>(self, ast: &Ast<'a, B>) -> UpdateOperator {
        unsafe {
            std::mem::transmute::<u8, UpdateOperator>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8,
            )
        }
    }
    #[inline]
    pub fn prefix<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn argument<'a>(self, ast: &Ast<'a, B>) -> SimpleAssignmentTarget<B> {
        SimpleAssignmentTarget(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .update_expression
                    .argument
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_operator<'a>(self, ast: &mut Ast<'a, B>, operator: UpdateOperator) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | operator as u8;
    }
    #[inline]
    pub fn set_prefix<'a>(self, ast: &mut Ast<'a, B>, prefix: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (prefix as u8) << 1u8;
    }
    #[inline]
    pub fn set_argument<'a>(self, ast: &mut Ast<'a, B>, argument: SimpleAssignmentTarget<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .update_expression
                .argument = SimpleAssignmentTarget((argument).0.into_raw());
        }
    }
}
impl<B> AssignmentExpression<B> {
    #[inline]
    pub fn operator<'a>(self, ast: &Ast<'a, B>) -> AssignmentOperator {
        unsafe {
            std::mem::transmute::<u8, AssignmentOperator>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 15u8,
            )
        }
    }
    #[inline]
    pub fn left<'a>(self, ast: &Ast<'a, B>) -> AssignmentTarget<B> {
        AssignmentTarget(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .assignment_expression
                    .left
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn right<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .assignment_expression
                    .right
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_operator<'a>(self, ast: &mut Ast<'a, B>, operator: AssignmentOperator) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 240u8) | operator as u8;
    }
    #[inline]
    pub fn set_left<'a>(self, ast: &mut Ast<'a, B>, left: AssignmentTarget<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .assignment_expression
                .left = AssignmentTarget((left).0.into_raw());
        }
    }
    #[inline]
    pub fn set_right<'a>(self, ast: &mut Ast<'a, B>, right: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .assignment_expression
                .right = Expr((right).0.into_raw());
        }
    }
}
impl<B> VariableDeclaration<B> {
    #[inline]
    pub fn kind<'a>(self, ast: &Ast<'a, B>) -> VariableKind {
        unsafe {
            std::mem::transmute::<u8, VariableKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 7u8,
            )
        }
    }
    #[inline]
    pub fn declare<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 3u8) & 1u8) != 0
    }
    #[inline]
    pub fn declarators<'a>(self, ast: &Ast<'a, B>) -> SubRange<VariableDeclarator<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .variable_declaration
                .declarators
        })
        .rebrand()
    }
    #[inline]
    pub fn set_kind<'a>(self, ast: &mut Ast<'a, B>, kind: VariableKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 248u8) | kind as u8;
    }
    #[inline]
    pub fn set_declare<'a>(self, ast: &mut Ast<'a, B>, declare: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 247u8) | (declare as u8) << 3u8;
    }
    #[inline]
    pub fn set_declarators<'a>(
        self,
        ast: &mut Ast<'a, B>,
        declarators: SubRange<VariableDeclarator<B>>,
    ) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .variable_declaration
                .declarators = (declarators).rebrand();
        }
    }
}
impl<B> VariableDeclarator<B> {
    #[inline]
    pub fn definite<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn id<'a>(self, ast: &Ast<'a, B>) -> BindingPattern<B> {
        BindingPattern(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .variable_declarator
                    .id
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .variable_declarator
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn init<'a>(self, ast: &Ast<'a, B>) -> Option<Expr<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .variable_declarator
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| Expr(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_definite<'a>(self, ast: &mut Ast<'a, B>, definite: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | definite as u8;
    }
    #[inline]
    pub fn set_id<'a>(self, ast: &mut Ast<'a, B>, id: BindingPattern<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .variable_declarator
                .id = BindingPattern((id).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_annotation<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .variable_declarator
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_annotation)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_init<'a>(self, ast: &mut Ast<'a, B>, init: Option<Expr<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .variable_declarator
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (init).map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> IfStatement<B> {
    #[inline]
    pub fn test<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .if_statement
                    .test
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn consequent<'a>(self, ast: &Ast<'a, B>) -> Stmt<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .if_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            Stmt(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn alternate<'a>(self, ast: &Ast<'a, B>) -> Option<Stmt<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .if_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| Stmt(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_test<'a>(self, ast: &mut Ast<'a, B>, test: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .if_statement
                .test = Expr((test).0.into_raw());
        }
    }
    #[inline]
    pub fn set_consequent<'a>(self, ast: &mut Ast<'a, B>, consequent: Stmt<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .if_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (consequent).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_alternate<'a>(self, ast: &mut Ast<'a, B>, alternate: Option<Stmt<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .if_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (alternate)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> SwitchStatement<B> {
    #[inline]
    pub fn discriminant<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .switch_statement
                    .discriminant
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn cases<'a>(self, ast: &Ast<'a, B>) -> SubRange<SwitchCase<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .switch_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_discriminant<'a>(self, ast: &mut Ast<'a, B>, discriminant: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .switch_statement
                .discriminant = Expr((discriminant).0.into_raw());
        }
    }
    #[inline]
    pub fn set_cases<'a>(self, ast: &mut Ast<'a, B>, cases: SubRange<SwitchCase<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .switch_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (cases).rebrand(),
                },
            );
        }
    }
}
impl<B> SwitchCase<B> {
    #[inline]
    pub fn test<'a>(self, ast: &Ast<'a, B>) -> Option<Expr<B>> {
        let raw = unsafe { ast.nodes.data_unchecked(self.0.into_raw()).switch_case.test };
        (raw != u32::MAX).then(|| Expr(NodeId::new(raw)))
    }
    #[inline]
    pub fn consequent<'a>(self, ast: &Ast<'a, B>) -> SubRange<Stmt<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .switch_case
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_test<'a>(self, ast: &mut Ast<'a, B>, test: Option<Expr<B>>) {
        let field_val: u32 = test.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .switch_case
                .test = field_val;
        }
    }
    #[inline]
    pub fn set_consequent<'a>(self, ast: &mut Ast<'a, B>, consequent: SubRange<Stmt<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .switch_case
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (consequent).rebrand(),
                },
            );
        }
    }
}
impl<B> ForStatement<B> {
    #[inline]
    pub fn init<'a>(self, ast: &Ast<'a, B>) -> Option<ForStatementInit<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_statement
                .init
        };
        (raw != u32::MAX).then(|| ForStatementInit(NodeId::new(raw)))
    }
    #[inline]
    pub fn test<'a>(self, ast: &Ast<'a, B>) -> Option<Expr<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| Expr(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn update<'a>(self, ast: &Ast<'a, B>) -> Option<Expr<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| Expr(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> Stmt<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            Stmt(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_init<'a>(self, ast: &mut Ast<'a, B>, init: Option<ForStatementInit<B>>) {
        let field_val: u32 = init.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .for_statement
                .init = field_val;
        }
    }
    #[inline]
    pub fn set_test<'a>(self, ast: &mut Ast<'a, B>, test: Option<Expr<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (test).map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_update<'a>(self, ast: &mut Ast<'a, B>, update: Option<Expr<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (update).map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: Stmt<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (body).node_id().into_raw(),
            };
        }
    }
}
impl<B> ForInStatement<B> {
    #[inline]
    pub fn left<'a>(self, ast: &Ast<'a, B>) -> ForStatementLeft<B> {
        ForStatementLeft(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .for_in_statement
                    .left
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn right<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_in_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            Expr(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> Stmt<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_in_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            Stmt(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_left<'a>(self, ast: &mut Ast<'a, B>, left: ForStatementLeft<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .for_in_statement
                .left = ForStatementLeft((left).0.into_raw());
        }
    }
    #[inline]
    pub fn set_right<'a>(self, ast: &mut Ast<'a, B>, right: Expr<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_in_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (right).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: Stmt<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_in_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (body).node_id().into_raw(),
            };
        }
    }
}
impl<B> ForOfStatement<B> {
    #[inline]
    pub fn r#await<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn left<'a>(self, ast: &Ast<'a, B>) -> ForStatementLeft<B> {
        ForStatementLeft(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .for_of_statement
                    .left
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn right<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_of_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            Expr(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> Stmt<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_of_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            Stmt(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_await<'a>(self, ast: &mut Ast<'a, B>, r#await: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | r#await as u8;
    }
    #[inline]
    pub fn set_left<'a>(self, ast: &mut Ast<'a, B>, left: ForStatementLeft<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .for_of_statement
                .left = ForStatementLeft((left).0.into_raw());
        }
    }
    #[inline]
    pub fn set_right<'a>(self, ast: &mut Ast<'a, B>, right: Expr<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_of_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (right).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: Stmt<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .for_of_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (body).node_id().into_raw(),
            };
        }
    }
}
impl<B> TryStatement<B> {
    #[inline]
    pub fn block<'a>(self, ast: &Ast<'a, B>) -> BlockStatement<B> {
        BlockStatement(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .try_statement
                    .block
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn handler<'a>(self, ast: &Ast<'a, B>) -> Option<CatchClause<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .try_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| CatchClause(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn finalizer<'a>(self, ast: &Ast<'a, B>) -> Option<BlockStatement<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .try_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| BlockStatement(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_block<'a>(self, ast: &mut Ast<'a, B>, block: BlockStatement<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .try_statement
                .block = BlockStatement((block).0.into_raw());
        }
    }
    #[inline]
    pub fn set_handler<'a>(self, ast: &mut Ast<'a, B>, handler: Option<CatchClause<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .try_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (handler).map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_finalizer<'a>(self, ast: &mut Ast<'a, B>, finalizer: Option<BlockStatement<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .try_statement
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (finalizer)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> CatchClause<B> {
    #[inline]
    pub fn param<'a>(self, ast: &Ast<'a, B>) -> Option<BindingPattern<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .catch_clause
                .param
        };
        (raw != u32::MAX).then(|| BindingPattern(NodeId::new(raw)))
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .catch_clause
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> BlockStatement<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .catch_clause
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            BlockStatement(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_param<'a>(self, ast: &mut Ast<'a, B>, param: Option<BindingPattern<B>>) {
        let field_val: u32 = param.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .catch_clause
                .param = field_val;
        }
    }
    #[inline]
    pub fn set_type_annotation<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .catch_clause
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_annotation)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: BlockStatement<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .catch_clause
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (body).node_id().into_raw(),
            };
        }
    }
}
impl<B> BreakStatement<B> {
    #[inline]
    pub fn label<'a>(self, ast: &Ast<'a, B>) -> Option<LabelIdentifier<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .break_statement
                .label
        };
        (raw != u32::MAX).then(|| LabelIdentifier(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_label<'a>(self, ast: &mut Ast<'a, B>, label: Option<LabelIdentifier<B>>) {
        let field_val: u32 = label.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .break_statement
                .label = field_val;
        }
    }
}
impl<B> ContinueStatement<B> {
    #[inline]
    pub fn label<'a>(self, ast: &Ast<'a, B>) -> Option<LabelIdentifier<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .continue_statement
                .label
        };
        (raw != u32::MAX).then(|| LabelIdentifier(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_label<'a>(self, ast: &mut Ast<'a, B>, label: Option<LabelIdentifier<B>>) {
        let field_val: u32 = label.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .continue_statement
                .label = field_val;
        }
    }
}
impl<B> LabeledStatement<B> {
    #[inline]
    pub fn label<'a>(self, ast: &Ast<'a, B>) -> LabelIdentifier<B> {
        LabelIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .labeled_statement
                    .label
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> Stmt<B> {
        Stmt(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .labeled_statement
                    .body
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_label<'a>(self, ast: &mut Ast<'a, B>, label: LabelIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .labeled_statement
                .label = LabelIdentifier((label).0.into_raw());
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: Stmt<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .labeled_statement
                .body = Stmt((body).0.into_raw());
        }
    }
}
impl<B> ExpressionStatement<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .expression_statement
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .expression_statement
                .expression = Expr((expression).0.into_raw());
        }
    }
}
impl<B> ReturnStatement<B> {
    #[inline]
    pub fn argument<'a>(self, ast: &Ast<'a, B>) -> Option<Expr<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .return_statement
                .argument
        };
        (raw != u32::MAX).then(|| Expr(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_argument<'a>(self, ast: &mut Ast<'a, B>, argument: Option<Expr<B>>) {
        let field_val: u32 = argument.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .return_statement
                .argument = field_val;
        }
    }
}
impl<B> ThrowStatement<B> {
    #[inline]
    pub fn argument<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .throw_statement
                    .argument
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_argument<'a>(self, ast: &mut Ast<'a, B>, argument: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .throw_statement
                .argument = Expr((argument).0.into_raw());
        }
    }
}
impl<B> DebuggerStatement<B> {}
impl<B> EmptyStatement<B> {}
impl<B> Directive<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> StringLiteral<B> {
        StringLiteral(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .directive
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .directive
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).utf8.rebrand() }
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: StringLiteral<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .directive
                .expression = StringLiteral((expression).0.into_raw());
        }
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: AstUtf8<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .directive
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    utf8: (value).rebrand(),
                },
            );
        }
    }
}
impl<B> Decorator<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .decorator
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .decorator
                .expression = Expr((expression).0.into_raw());
        }
    }
}
impl<B> Class<B> {
    #[inline]
    pub fn class_type<'a>(self, ast: &Ast<'a, B>) -> ClassType {
        unsafe {
            std::mem::transmute::<u8, ClassType>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8,
            )
        }
    }
    #[inline]
    pub fn r#abstract<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn declare<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 2u8) & 1u8) != 0
    }
    #[inline]
    pub fn id<'a>(self, ast: &Ast<'a, B>) -> Option<BindingIdentifier<B>> {
        let raw = unsafe { ast.nodes.data_unchecked(self.0.into_raw()).class.id };
        (raw != u32::MAX).then(|| BindingIdentifier(NodeId::new(raw)))
    }
    #[inline]
    pub fn decorators<'a>(self, ast: &Ast<'a, B>) -> SubRange<Decorator<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .class
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn type_parameters<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterDeclaration<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .class
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeParameterDeclaration(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn super_class<'a>(self, ast: &Ast<'a, B>) -> Option<Expr<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .class
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| Expr(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn super_type_arguments<'a>(
        self,
        ast: &Ast<'a, B>,
    ) -> Option<TsTypeParameterInstantiation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .class
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(4usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeParameterInstantiation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn implements<'a>(self, ast: &Ast<'a, B>) -> SubRange<TsClassImplements<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .class
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(5usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> ClassBody<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .class
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(7usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ClassBody(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_class_type<'a>(self, ast: &mut Ast<'a, B>, class_type: ClassType) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | class_type as u8;
    }
    #[inline]
    pub fn set_abstract<'a>(self, ast: &mut Ast<'a, B>, r#abstract: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (r#abstract as u8) << 1u8;
    }
    #[inline]
    pub fn set_declare<'a>(self, ast: &mut Ast<'a, B>, declare: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 251u8) | (declare as u8) << 2u8;
    }
    #[inline]
    pub fn set_id<'a>(self, ast: &mut Ast<'a, B>, id: Option<BindingIdentifier<B>>) {
        let field_val: u32 = id.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes.data_mut_unchecked(self.0.into_raw()).class.id = field_val;
        }
    }
    #[inline]
    pub fn set_decorators<'a>(self, ast: &mut Ast<'a, B>, decorators: SubRange<Decorator<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .class
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (decorators).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_type_parameters<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .class
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_parameters)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_super_class<'a>(self, ast: &mut Ast<'a, B>, super_class: Option<Expr<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .class
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (super_class)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_super_type_arguments<'a>(
        self,
        ast: &mut Ast<'a, B>,
        super_type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .class
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(4usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (super_type_arguments)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_implements<'a>(
        self,
        ast: &mut Ast<'a, B>,
        implements: SubRange<TsClassImplements<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .class
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(5usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (implements).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: ClassBody<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .class
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(7usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (body).node_id().into_raw(),
            };
        }
    }
}
impl<B> ClassBody<B> {
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> SubRange<ClassElement<B>> {
        (unsafe { ast.nodes.data_unchecked(self.0.into_raw()).class_body.body }).rebrand()
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: SubRange<ClassElement<B>>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .class_body
                .body = (body).rebrand();
        }
    }
}
impl<B> MethodDefinition<B> {
    #[inline]
    pub fn kind<'a>(self, ast: &Ast<'a, B>) -> MethodDefinitionKind {
        unsafe {
            std::mem::transmute::<u8, MethodDefinitionKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 3u8,
            )
        }
    }
    #[inline]
    pub fn computed<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 2u8) & 1u8) != 0
    }
    #[inline]
    pub fn r#static<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 3u8) & 1u8) != 0
    }
    #[inline]
    pub fn r#override<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 4u8) & 1u8) != 0
    }
    #[inline]
    pub fn optional<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 5u8) & 1u8) != 0
    }
    #[inline]
    pub fn r#abstract<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 6u8) & 1u8) != 0
    }
    #[inline]
    pub fn accessibility<'a>(self, ast: &Ast<'a, B>) -> Accessibility {
        unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .method_definition
                .accessibility
        }
    }
    #[inline]
    pub fn decorators<'a>(self, ast: &Ast<'a, B>) -> SubRange<Decorator<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .method_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn key<'a>(self, ast: &Ast<'a, B>) -> PropertyKey<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .method_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            PropertyKey(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> Function<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .method_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            Function(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_kind<'a>(self, ast: &mut Ast<'a, B>, kind: MethodDefinitionKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 252u8) | kind as u8;
    }
    #[inline]
    pub fn set_computed<'a>(self, ast: &mut Ast<'a, B>, computed: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 251u8) | (computed as u8) << 2u8;
    }
    #[inline]
    pub fn set_static<'a>(self, ast: &mut Ast<'a, B>, r#static: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 247u8) | (r#static as u8) << 3u8;
    }
    #[inline]
    pub fn set_override<'a>(self, ast: &mut Ast<'a, B>, r#override: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 239u8) | (r#override as u8) << 4u8;
    }
    #[inline]
    pub fn set_optional<'a>(self, ast: &mut Ast<'a, B>, optional: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 223u8) | (optional as u8) << 5u8;
    }
    #[inline]
    pub fn set_abstract<'a>(self, ast: &mut Ast<'a, B>, r#abstract: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 191u8) | (r#abstract as u8) << 6u8;
    }
    #[inline]
    pub fn set_accessibility<'a>(self, ast: &mut Ast<'a, B>, accessibility: Accessibility) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .method_definition
                .accessibility = accessibility;
        }
    }
    #[inline]
    pub fn set_decorators<'a>(self, ast: &mut Ast<'a, B>, decorators: SubRange<Decorator<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .method_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (decorators).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_key<'a>(self, ast: &mut Ast<'a, B>, key: PropertyKey<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .method_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (key).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: Function<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .method_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (value).node_id().into_raw(),
            };
        }
    }
}
impl<B> PropertyDefinition<B> {
    #[inline]
    pub fn computed<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn r#static<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn accessor<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 2u8) & 1u8) != 0
    }
    #[inline]
    pub fn declare<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 3u8) & 1u8) != 0
    }
    #[inline]
    pub fn r#override<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 4u8) & 1u8) != 0
    }
    #[inline]
    pub fn optional<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 5u8) & 1u8) != 0
    }
    #[inline]
    pub fn definite<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 6u8) & 1u8) != 0
    }
    #[inline]
    pub fn readonly<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 7u8) & 1u8) != 0
    }
    #[inline]
    pub fn r#abstract<'a>(self, ast: &Ast<'a, B>) -> bool {
        unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .property_definition
                .r#abstract
        }
    }
    #[inline]
    pub fn accessibility<'a>(self, ast: &Ast<'a, B>) -> Accessibility {
        unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .property_definition
                .accessibility
        }
    }
    #[inline]
    pub fn decorators<'a>(self, ast: &Ast<'a, B>) -> SubRange<Decorator<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .property_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn key<'a>(self, ast: &Ast<'a, B>) -> PropertyKey<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .property_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            PropertyKey(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .property_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> Option<Expr<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .property_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(4usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| Expr(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_computed<'a>(self, ast: &mut Ast<'a, B>, computed: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | computed as u8;
    }
    #[inline]
    pub fn set_static<'a>(self, ast: &mut Ast<'a, B>, r#static: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (r#static as u8) << 1u8;
    }
    #[inline]
    pub fn set_accessor<'a>(self, ast: &mut Ast<'a, B>, accessor: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 251u8) | (accessor as u8) << 2u8;
    }
    #[inline]
    pub fn set_declare<'a>(self, ast: &mut Ast<'a, B>, declare: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 247u8) | (declare as u8) << 3u8;
    }
    #[inline]
    pub fn set_override<'a>(self, ast: &mut Ast<'a, B>, r#override: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 239u8) | (r#override as u8) << 4u8;
    }
    #[inline]
    pub fn set_optional<'a>(self, ast: &mut Ast<'a, B>, optional: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 223u8) | (optional as u8) << 5u8;
    }
    #[inline]
    pub fn set_definite<'a>(self, ast: &mut Ast<'a, B>, definite: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 191u8) | (definite as u8) << 6u8;
    }
    #[inline]
    pub fn set_readonly<'a>(self, ast: &mut Ast<'a, B>, readonly: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 127u8) | (readonly as u8) << 7u8;
    }
    #[inline]
    pub fn set_abstract<'a>(self, ast: &mut Ast<'a, B>, r#abstract: bool) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .property_definition
                .r#abstract = r#abstract;
        }
    }
    #[inline]
    pub fn set_accessibility<'a>(self, ast: &mut Ast<'a, B>, accessibility: Accessibility) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .property_definition
                .accessibility = accessibility;
        }
    }
    #[inline]
    pub fn set_decorators<'a>(self, ast: &mut Ast<'a, B>, decorators: SubRange<Decorator<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .property_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (decorators).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_key<'a>(self, ast: &mut Ast<'a, B>, key: PropertyKey<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .property_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (key).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_type_annotation<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .property_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_annotation)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: Option<Expr<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .property_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(4usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (value).map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> StaticBlock<B> {
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> SubRange<Stmt<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .static_block
                .body
        })
        .rebrand()
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: SubRange<Stmt<B>>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .static_block
                .body = (body).rebrand();
        }
    }
}
impl<B> Function<B> {
    #[inline]
    pub fn function_type<'a>(self, ast: &Ast<'a, B>) -> FunctionType {
        unsafe {
            std::mem::transmute::<u8, FunctionType>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8,
            )
        }
    }
    #[inline]
    pub fn generator<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn r#async<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 2u8) & 1u8) != 0
    }
    #[inline]
    pub fn id<'a>(self, ast: &Ast<'a, B>) -> Option<BindingIdentifier<B>> {
        let raw = unsafe { ast.nodes.data_unchecked(self.0.into_raw()).function.id };
        (raw != u32::MAX).then(|| BindingIdentifier(NodeId::new(raw)))
    }
    #[inline]
    pub fn type_parameters<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterDeclaration<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeParameterDeclaration(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn this_param<'a>(self, ast: &Ast<'a, B>) -> Option<TsThisParameter<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsThisParameter(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn params<'a>(self, ast: &Ast<'a, B>) -> FormalParameters<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            FormalParameters(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn return_type<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> FunctionBody<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(4usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            FunctionBody(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_function_type<'a>(self, ast: &mut Ast<'a, B>, function_type: FunctionType) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | function_type as u8;
    }
    #[inline]
    pub fn set_generator<'a>(self, ast: &mut Ast<'a, B>, generator: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (generator as u8) << 1u8;
    }
    #[inline]
    pub fn set_async<'a>(self, ast: &mut Ast<'a, B>, r#async: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 251u8) | (r#async as u8) << 2u8;
    }
    #[inline]
    pub fn set_id<'a>(self, ast: &mut Ast<'a, B>, id: Option<BindingIdentifier<B>>) {
        let field_val: u32 = id.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes.data_mut_unchecked(self.0.into_raw()).function.id = field_val;
        }
    }
    #[inline]
    pub fn set_type_parameters<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_parameters)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_this_param<'a>(self, ast: &mut Ast<'a, B>, this_param: Option<TsThisParameter<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (this_param)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_params<'a>(self, ast: &mut Ast<'a, B>, params: FormalParameters<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (params).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_return_type<'a>(
        self,
        ast: &mut Ast<'a, B>,
        return_type: Option<TsTypeAnnotation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (return_type)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: FunctionBody<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(4usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (body).node_id().into_raw(),
            };
        }
    }
}
impl<B> FunctionBody<B> {
    #[inline]
    pub fn directives<'a>(self, ast: &Ast<'a, B>) -> SubRange<Directive<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function_body
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> SubRange<Stmt<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function_body
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_directives<'a>(self, ast: &mut Ast<'a, B>, directives: SubRange<Directive<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function_body
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (directives).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: SubRange<Stmt<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .function_body
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (body).rebrand(),
                },
            );
        }
    }
}
impl<B> BlockStatement<B> {
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> SubRange<Stmt<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .block_statement
                .body
        })
        .rebrand()
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: SubRange<Stmt<B>>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .block_statement
                .body = (body).rebrand();
        }
    }
}
impl<B> WhileStatement<B> {
    #[inline]
    pub fn test<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .while_statement
                    .test
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> Stmt<B> {
        Stmt(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .while_statement
                    .body
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_test<'a>(self, ast: &mut Ast<'a, B>, test: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .while_statement
                .test = Expr((test).0.into_raw());
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: Stmt<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .while_statement
                .body = Stmt((body).0.into_raw());
        }
    }
}
impl<B> DoWhileStatement<B> {
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> Stmt<B> {
        Stmt(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .do_while_statement
                    .body
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn test<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .do_while_statement
                    .test
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: Stmt<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .do_while_statement
                .body = Stmt((body).0.into_raw());
        }
    }
    #[inline]
    pub fn set_test<'a>(self, ast: &mut Ast<'a, B>, test: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .do_while_statement
                .test = Expr((test).0.into_raw());
        }
    }
}
impl<B> WithStatement<B> {
    #[inline]
    pub fn object<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .with_statement
                    .object
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> Stmt<B> {
        Stmt(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .with_statement
                    .body
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_object<'a>(self, ast: &mut Ast<'a, B>, object: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .with_statement
                .object = Expr((object).0.into_raw());
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: Stmt<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .with_statement
                .body = Stmt((body).0.into_raw());
        }
    }
}
impl<B> FormalParameters<B> {
    #[inline]
    pub fn kind<'a>(self, ast: &Ast<'a, B>) -> FormalParameterKind {
        unsafe {
            std::mem::transmute::<u8, FormalParameterKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 3u8,
            )
        }
    }
    #[inline]
    pub fn rest<'a>(self, ast: &Ast<'a, B>) -> Option<FormalParameterRest<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameters
                .rest
        };
        (raw != u32::MAX).then(|| FormalParameterRest(NodeId::new(raw)))
    }
    #[inline]
    pub fn items<'a>(self, ast: &Ast<'a, B>) -> SubRange<FormalParameterItem<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameters
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_kind<'a>(self, ast: &mut Ast<'a, B>, kind: FormalParameterKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 252u8) | kind as u8;
    }
    #[inline]
    pub fn set_rest<'a>(self, ast: &mut Ast<'a, B>, rest: Option<FormalParameterRest<B>>) {
        let field_val: u32 = rest.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .formal_parameters
                .rest = field_val;
        }
    }
    #[inline]
    pub fn set_items<'a>(self, ast: &mut Ast<'a, B>, items: SubRange<FormalParameterItem<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameters
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (items).rebrand(),
                },
            );
        }
    }
}
impl<B> FormalParameter<B> {
    #[inline]
    pub fn optional<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn pattern<'a>(self, ast: &Ast<'a, B>) -> FormalParameterPattern<B> {
        FormalParameterPattern(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .formal_parameter
                    .pattern
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn decorators<'a>(self, ast: &Ast<'a, B>) -> SubRange<Decorator<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameter
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameter
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn initializer<'a>(self, ast: &Ast<'a, B>) -> Option<Expr<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameter
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| Expr(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_optional<'a>(self, ast: &mut Ast<'a, B>, optional: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | optional as u8;
    }
    #[inline]
    pub fn set_pattern<'a>(self, ast: &mut Ast<'a, B>, pattern: FormalParameterPattern<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .formal_parameter
                .pattern = FormalParameterPattern((pattern).0.into_raw());
        }
    }
    #[inline]
    pub fn set_decorators<'a>(self, ast: &mut Ast<'a, B>, decorators: SubRange<Decorator<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameter
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (decorators).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_type_annotation<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameter
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_annotation)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_initializer<'a>(self, ast: &mut Ast<'a, B>, initializer: Option<Expr<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameter
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (initializer)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> FormalParameterRest<B> {
    #[inline]
    pub fn argument<'a>(self, ast: &Ast<'a, B>) -> FormalParameterPattern<B> {
        FormalParameterPattern(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .formal_parameter_rest
                    .argument
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn decorators<'a>(self, ast: &Ast<'a, B>) -> SubRange<Decorator<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameter_rest
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameter_rest
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_argument<'a>(self, ast: &mut Ast<'a, B>, argument: FormalParameterPattern<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .formal_parameter_rest
                .argument = FormalParameterPattern((argument).0.into_raw());
        }
    }
    #[inline]
    pub fn set_decorators<'a>(self, ast: &mut Ast<'a, B>, decorators: SubRange<Decorator<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameter_rest
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (decorators).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_type_annotation<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .formal_parameter_rest
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_annotation)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> ArrayExpression<B> {
    #[inline]
    pub fn elements<'a>(self, ast: &Ast<'a, B>) -> SubRange<Option<Argument<B>>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .array_expression
                .elements
        })
        .rebrand()
    }
    #[inline]
    pub fn set_elements<'a>(self, ast: &mut Ast<'a, B>, elements: SubRange<Option<Argument<B>>>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .array_expression
                .elements = (elements).rebrand();
        }
    }
}
impl<B> ObjectExpression<B> {
    #[inline]
    pub fn properties<'a>(self, ast: &Ast<'a, B>) -> SubRange<ObjectPropertyKind<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .object_expression
                .properties
        })
        .rebrand()
    }
    #[inline]
    pub fn set_properties<'a>(
        self,
        ast: &mut Ast<'a, B>,
        properties: SubRange<ObjectPropertyKind<B>>,
    ) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .object_expression
                .properties = (properties).rebrand();
        }
    }
}
impl<B> SpreadElement<B> {
    #[inline]
    pub fn argument<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .spread_element
                    .argument
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_argument<'a>(self, ast: &mut Ast<'a, B>, argument: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .spread_element
                .argument = Expr((argument).0.into_raw());
        }
    }
}
impl<B> ObjectProperty<B> {
    #[inline]
    pub fn kind<'a>(self, ast: &Ast<'a, B>) -> PropertyKind {
        unsafe {
            std::mem::transmute::<u8, PropertyKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 3u8,
            )
        }
    }
    #[inline]
    pub fn method<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 2u8) & 1u8) != 0
    }
    #[inline]
    pub fn shorthand<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 3u8) & 1u8) != 0
    }
    #[inline]
    pub fn computed<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 4u8) & 1u8) != 0
    }
    #[inline]
    pub fn key<'a>(self, ast: &Ast<'a, B>) -> PropertyKey<B> {
        PropertyKey(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .object_property
                    .key
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .object_property
                    .value
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_kind<'a>(self, ast: &mut Ast<'a, B>, kind: PropertyKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 252u8) | kind as u8;
    }
    #[inline]
    pub fn set_method<'a>(self, ast: &mut Ast<'a, B>, method: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 251u8) | (method as u8) << 2u8;
    }
    #[inline]
    pub fn set_shorthand<'a>(self, ast: &mut Ast<'a, B>, shorthand: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 247u8) | (shorthand as u8) << 3u8;
    }
    #[inline]
    pub fn set_computed<'a>(self, ast: &mut Ast<'a, B>, computed: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 239u8) | (computed as u8) << 4u8;
    }
    #[inline]
    pub fn set_key<'a>(self, ast: &mut Ast<'a, B>, key: PropertyKey<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .object_property
                .key = PropertyKey((key).0.into_raw());
        }
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .object_property
                .value = Expr((value).0.into_raw());
        }
    }
}
impl<B> ParenthesizedExpression<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .parenthesized_expression
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .parenthesized_expression
                .expression = Expr((expression).0.into_raw());
        }
    }
}
impl<B> ArrowFunctionExpression<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn r#async<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn type_parameters<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterDeclaration<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .arrow_function_expression
                .type_parameters
        };
        (raw != u32::MAX).then(|| TsTypeParameterDeclaration(NodeId::new(raw)))
    }
    #[inline]
    pub fn params<'a>(self, ast: &Ast<'a, B>) -> FormalParameters<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .arrow_function_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            FormalParameters(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn return_type<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .arrow_function_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> ArrowFunctionBody<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .arrow_function_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ArrowFunctionBody(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | expression as u8;
    }
    #[inline]
    pub fn set_async<'a>(self, ast: &mut Ast<'a, B>, r#async: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (r#async as u8) << 1u8;
    }
    #[inline]
    pub fn set_type_parameters<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
    ) {
        let field_val: u32 = type_parameters.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .arrow_function_expression
                .type_parameters = field_val;
        }
    }
    #[inline]
    pub fn set_params<'a>(self, ast: &mut Ast<'a, B>, params: FormalParameters<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .arrow_function_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (params).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_return_type<'a>(
        self,
        ast: &mut Ast<'a, B>,
        return_type: Option<TsTypeAnnotation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .arrow_function_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (return_type)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: ArrowFunctionBody<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .arrow_function_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (body).node_id().into_raw(),
            };
        }
    }
}
impl<B> SequenceExpression<B> {
    #[inline]
    pub fn expressions<'a>(self, ast: &Ast<'a, B>) -> SubRange<Expr<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .sequence_expression
                .expressions
        })
        .rebrand()
    }
    #[inline]
    pub fn set_expressions<'a>(self, ast: &mut Ast<'a, B>, expressions: SubRange<Expr<B>>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .sequence_expression
                .expressions = (expressions).rebrand();
        }
    }
}
impl<B> MemberExpression<B> {
    #[inline]
    pub fn computed<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn optional<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn object<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .member_expression
                    .object
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn property<'a>(self, ast: &Ast<'a, B>) -> PropertyKey<B> {
        PropertyKey(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .member_expression
                    .property
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_computed<'a>(self, ast: &mut Ast<'a, B>, computed: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | computed as u8;
    }
    #[inline]
    pub fn set_optional<'a>(self, ast: &mut Ast<'a, B>, optional: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (optional as u8) << 1u8;
    }
    #[inline]
    pub fn set_object<'a>(self, ast: &mut Ast<'a, B>, object: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .member_expression
                .object = Expr((object).0.into_raw());
        }
    }
    #[inline]
    pub fn set_property<'a>(self, ast: &mut Ast<'a, B>, property: PropertyKey<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .member_expression
                .property = PropertyKey((property).0.into_raw());
        }
    }
}
impl<B> CallExpression<B> {
    #[inline]
    pub fn optional<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn pure<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn callee<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .call_expression
                    .callee
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_arguments<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterInstantiation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .call_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeParameterInstantiation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn arguments<'a>(self, ast: &Ast<'a, B>) -> SubRange<Argument<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .call_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_optional<'a>(self, ast: &mut Ast<'a, B>, optional: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | optional as u8;
    }
    #[inline]
    pub fn set_pure<'a>(self, ast: &mut Ast<'a, B>, pure: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (pure as u8) << 1u8;
    }
    #[inline]
    pub fn set_callee<'a>(self, ast: &mut Ast<'a, B>, callee: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .call_expression
                .callee = Expr((callee).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_arguments<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .call_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_arguments)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_arguments<'a>(self, ast: &mut Ast<'a, B>, arguments: SubRange<Argument<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .call_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (arguments).rebrand(),
                },
            );
        }
    }
}
impl<B> ChainExpression<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .chain_expression
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .chain_expression
                .expression = Expr((expression).0.into_raw());
        }
    }
}
impl<B> TaggedTemplateExpression<B> {
    #[inline]
    pub fn tag<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .tagged_template_expression
                    .tag
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_arguments<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterInstantiation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .tagged_template_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeParameterInstantiation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn quasi<'a>(self, ast: &Ast<'a, B>) -> TemplateLiteral<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .tagged_template_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            TemplateLiteral(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_tag<'a>(self, ast: &mut Ast<'a, B>, tag: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .tagged_template_expression
                .tag = Expr((tag).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_arguments<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .tagged_template_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_arguments)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_quasi<'a>(self, ast: &mut Ast<'a, B>, quasi: TemplateLiteral<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .tagged_template_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (quasi).node_id().into_raw(),
            };
        }
    }
}
impl<B> NewExpression<B> {
    #[inline]
    pub fn callee<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .new_expression
                    .callee
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_arguments<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterInstantiation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .new_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeParameterInstantiation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn arguments<'a>(self, ast: &Ast<'a, B>) -> SubRange<Argument<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .new_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_callee<'a>(self, ast: &mut Ast<'a, B>, callee: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .new_expression
                .callee = Expr((callee).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_arguments<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .new_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_arguments)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_arguments<'a>(self, ast: &mut Ast<'a, B>, arguments: SubRange<Argument<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .new_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (arguments).rebrand(),
                },
            );
        }
    }
}
impl<B> AwaitExpression<B> {
    #[inline]
    pub fn argument<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .await_expression
                    .argument
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_argument<'a>(self, ast: &mut Ast<'a, B>, argument: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .await_expression
                .argument = Expr((argument).0.into_raw());
        }
    }
}
impl<B> YieldExpression<B> {
    #[inline]
    pub fn delegate<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn argument<'a>(self, ast: &Ast<'a, B>) -> Option<Expr<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .yield_expression
                .argument
        };
        (raw != u32::MAX).then(|| Expr(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_delegate<'a>(self, ast: &mut Ast<'a, B>, delegate: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | delegate as u8;
    }
    #[inline]
    pub fn set_argument<'a>(self, ast: &mut Ast<'a, B>, argument: Option<Expr<B>>) {
        let field_val: u32 = argument.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .yield_expression
                .argument = field_val;
        }
    }
}
impl<B> MetaProperty<B> {
    #[inline]
    pub fn meta<'a>(self, ast: &Ast<'a, B>) -> IdentifierName<B> {
        IdentifierName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .meta_property
                    .meta
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn property<'a>(self, ast: &Ast<'a, B>) -> IdentifierName<B> {
        IdentifierName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .meta_property
                    .property
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_meta<'a>(self, ast: &mut Ast<'a, B>, meta: IdentifierName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .meta_property
                .meta = IdentifierName((meta).0.into_raw());
        }
    }
    #[inline]
    pub fn set_property<'a>(self, ast: &mut Ast<'a, B>, property: IdentifierName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .meta_property
                .property = IdentifierName((property).0.into_raw());
        }
    }
}
impl<B> ImportExpression<B> {
    #[inline]
    pub fn sync<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn source<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .import_expression
                    .source
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn options<'a>(self, ast: &Ast<'a, B>) -> Option<Expr<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .import_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| Expr(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn phase<'a>(self, ast: &Ast<'a, B>) -> Option<ImportPhase> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .import_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_import_phase as u8;
                (raw != u8::MAX).then(|| std::mem::transmute::<u8, ImportPhase>(raw))
            }
        }
    }
    #[inline]
    pub fn set_sync<'a>(self, ast: &mut Ast<'a, B>, sync: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | sync as u8;
    }
    #[inline]
    pub fn set_source<'a>(self, ast: &mut Ast<'a, B>, source: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .import_expression
                .source = Expr((source).0.into_raw());
        }
    }
    #[inline]
    pub fn set_options<'a>(self, ast: &mut Ast<'a, B>, options: Option<Expr<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .import_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (options).map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_phase<'a>(self, ast: &mut Ast<'a, B>, phase: Option<ImportPhase>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .import_expression
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_import_phase: (phase).map_or(u32::from(u8::MAX), |phase| phase as u32),
            };
        }
    }
}
impl<B> ImportDeclaration<B> {
    #[inline]
    pub fn import_kind<'a>(self, ast: &Ast<'a, B>) -> ImportOrExportKind {
        unsafe {
            std::mem::transmute::<u8, ImportOrExportKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8,
            )
        }
    }
    #[inline]
    pub fn source<'a>(self, ast: &Ast<'a, B>) -> StringLiteral<B> {
        StringLiteral(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .import_declaration
                    .source
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn specifiers<'a>(self, ast: &Ast<'a, B>) -> SubRange<ImportDeclarationSpecifier<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .import_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn attributes<'a>(self, ast: &Ast<'a, B>) -> SubRange<ImportAttribute<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .import_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn phase<'a>(self, ast: &Ast<'a, B>) -> Option<ImportPhase> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .import_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(4usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_import_phase as u8;
                (raw != u8::MAX).then(|| std::mem::transmute::<u8, ImportPhase>(raw))
            }
        }
    }
    #[inline]
    pub fn set_import_kind<'a>(self, ast: &mut Ast<'a, B>, import_kind: ImportOrExportKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | import_kind as u8;
    }
    #[inline]
    pub fn set_source<'a>(self, ast: &mut Ast<'a, B>, source: StringLiteral<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .import_declaration
                .source = StringLiteral((source).0.into_raw());
        }
    }
    #[inline]
    pub fn set_specifiers<'a>(
        self,
        ast: &mut Ast<'a, B>,
        specifiers: SubRange<ImportDeclarationSpecifier<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .import_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (specifiers).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_attributes<'a>(
        self,
        ast: &mut Ast<'a, B>,
        attributes: SubRange<ImportAttribute<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .import_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (attributes).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_phase<'a>(self, ast: &mut Ast<'a, B>, phase: Option<ImportPhase>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .import_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(4usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_import_phase: (phase).map_or(u32::from(u8::MAX), |phase| phase as u32),
            };
        }
    }
}
impl<B> ImportSpecifier<B> {
    #[inline]
    pub fn import_kind<'a>(self, ast: &Ast<'a, B>) -> ImportOrExportKind {
        unsafe {
            std::mem::transmute::<u8, ImportOrExportKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8,
            )
        }
    }
    #[inline]
    pub fn imported<'a>(self, ast: &Ast<'a, B>) -> ModuleExportName<B> {
        ModuleExportName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .import_specifier
                    .imported
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn local<'a>(self, ast: &Ast<'a, B>) -> BindingIdentifier<B> {
        BindingIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .import_specifier
                    .local
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_import_kind<'a>(self, ast: &mut Ast<'a, B>, import_kind: ImportOrExportKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | import_kind as u8;
    }
    #[inline]
    pub fn set_imported<'a>(self, ast: &mut Ast<'a, B>, imported: ModuleExportName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .import_specifier
                .imported = ModuleExportName((imported).0.into_raw());
        }
    }
    #[inline]
    pub fn set_local<'a>(self, ast: &mut Ast<'a, B>, local: BindingIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .import_specifier
                .local = BindingIdentifier((local).0.into_raw());
        }
    }
}
impl<B> ImportDefaultSpecifier<B> {
    #[inline]
    pub fn local<'a>(self, ast: &Ast<'a, B>) -> BindingIdentifier<B> {
        BindingIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .import_default_specifier
                    .local
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_local<'a>(self, ast: &mut Ast<'a, B>, local: BindingIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .import_default_specifier
                .local = BindingIdentifier((local).0.into_raw());
        }
    }
}
impl<B> ImportNamespaceSpecifier<B> {
    #[inline]
    pub fn local<'a>(self, ast: &Ast<'a, B>) -> BindingIdentifier<B> {
        BindingIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .import_namespace_specifier
                    .local
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_local<'a>(self, ast: &mut Ast<'a, B>, local: BindingIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .import_namespace_specifier
                .local = BindingIdentifier((local).0.into_raw());
        }
    }
}
impl<B> ImportAttribute<B> {
    #[inline]
    pub fn key<'a>(self, ast: &Ast<'a, B>) -> ModuleExportName<B> {
        ModuleExportName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .import_attribute
                    .key
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> StringLiteral<B> {
        StringLiteral(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .import_attribute
                    .value
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_key<'a>(self, ast: &mut Ast<'a, B>, key: ModuleExportName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .import_attribute
                .key = ModuleExportName((key).0.into_raw());
        }
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: StringLiteral<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .import_attribute
                .value = StringLiteral((value).0.into_raw());
        }
    }
}
impl<B> ExportNamedDeclaration<B> {
    #[inline]
    pub fn export_kind<'a>(self, ast: &Ast<'a, B>) -> ImportOrExportKind {
        unsafe {
            std::mem::transmute::<u8, ImportOrExportKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8,
            )
        }
    }
    #[inline]
    pub fn declaration<'a>(self, ast: &Ast<'a, B>) -> Option<Decl<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .export_named_declaration
                .declaration
        };
        (raw != u32::MAX).then(|| Decl(NodeId::new(raw)))
    }
    #[inline]
    pub fn specifiers<'a>(self, ast: &Ast<'a, B>) -> SubRange<ExportSpecifier<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .export_named_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn source<'a>(self, ast: &Ast<'a, B>) -> Option<StringLiteral<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .export_named_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| StringLiteral(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn attributes<'a>(self, ast: &Ast<'a, B>) -> SubRange<ImportAttribute<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .export_named_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_export_kind<'a>(self, ast: &mut Ast<'a, B>, export_kind: ImportOrExportKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | export_kind as u8;
    }
    #[inline]
    pub fn set_declaration<'a>(self, ast: &mut Ast<'a, B>, declaration: Option<Decl<B>>) {
        let field_val: u32 = declaration.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .export_named_declaration
                .declaration = field_val;
        }
    }
    #[inline]
    pub fn set_specifiers<'a>(
        self,
        ast: &mut Ast<'a, B>,
        specifiers: SubRange<ExportSpecifier<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .export_named_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (specifiers).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_source<'a>(self, ast: &mut Ast<'a, B>, source: Option<StringLiteral<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .export_named_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (source).map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_attributes<'a>(
        self,
        ast: &mut Ast<'a, B>,
        attributes: SubRange<ImportAttribute<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .export_named_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (attributes).rebrand(),
                },
            );
        }
    }
}
impl<B> ExportDefaultDeclaration<B> {
    #[inline]
    pub fn declaration<'a>(self, ast: &Ast<'a, B>) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .export_default_declaration
                    .declaration
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_declaration<'a>(
        self,
        ast: &mut Ast<'a, B>,
        declaration: ExportDefaultDeclarationKind<B>,
    ) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .export_default_declaration
                .declaration = ExportDefaultDeclarationKind((declaration).0.into_raw());
        }
    }
}
impl<B> ExportAllDeclaration<B> {
    #[inline]
    pub fn export_kind<'a>(self, ast: &Ast<'a, B>) -> ImportOrExportKind {
        unsafe {
            std::mem::transmute::<u8, ImportOrExportKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8,
            )
        }
    }
    #[inline]
    pub fn exported<'a>(self, ast: &Ast<'a, B>) -> Option<ModuleExportName<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .export_all_declaration
                .exported
        };
        (raw != u32::MAX).then(|| ModuleExportName(NodeId::new(raw)))
    }
    #[inline]
    pub fn source<'a>(self, ast: &Ast<'a, B>) -> StringLiteral<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .export_all_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            StringLiteral(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn attributes<'a>(self, ast: &Ast<'a, B>) -> SubRange<ImportAttribute<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .export_all_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_export_kind<'a>(self, ast: &mut Ast<'a, B>, export_kind: ImportOrExportKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | export_kind as u8;
    }
    #[inline]
    pub fn set_exported<'a>(self, ast: &mut Ast<'a, B>, exported: Option<ModuleExportName<B>>) {
        let field_val: u32 = exported.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .export_all_declaration
                .exported = field_val;
        }
    }
    #[inline]
    pub fn set_source<'a>(self, ast: &mut Ast<'a, B>, source: StringLiteral<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .export_all_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (source).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_attributes<'a>(
        self,
        ast: &mut Ast<'a, B>,
        attributes: SubRange<ImportAttribute<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .export_all_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (attributes).rebrand(),
                },
            );
        }
    }
}
impl<B> ExportSpecifier<B> {
    #[inline]
    pub fn export_kind<'a>(self, ast: &Ast<'a, B>) -> ImportOrExportKind {
        unsafe {
            std::mem::transmute::<u8, ImportOrExportKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8,
            )
        }
    }
    #[inline]
    pub fn local<'a>(self, ast: &Ast<'a, B>) -> ModuleExportName<B> {
        ModuleExportName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .export_specifier
                    .local
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn exported<'a>(self, ast: &Ast<'a, B>) -> ModuleExportName<B> {
        ModuleExportName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .export_specifier
                    .exported
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_export_kind<'a>(self, ast: &mut Ast<'a, B>, export_kind: ImportOrExportKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | export_kind as u8;
    }
    #[inline]
    pub fn set_local<'a>(self, ast: &mut Ast<'a, B>, local: ModuleExportName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .export_specifier
                .local = ModuleExportName((local).0.into_raw());
        }
    }
    #[inline]
    pub fn set_exported<'a>(self, ast: &mut Ast<'a, B>, exported: ModuleExportName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .export_specifier
                .exported = ModuleExportName((exported).0.into_raw());
        }
    }
}
impl<B> Hashbang<B> {
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        (unsafe { ast.nodes.data_unchecked(self.0.into_raw()).hashbang.value }).rebrand()
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: AstUtf8<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .hashbang
                .value = (value).rebrand();
        }
    }
}
impl<B> TsFunction<B> {
    #[inline]
    pub fn generator<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn r#async<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn declare<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 2u8) & 1u8) != 0
    }
    #[inline]
    pub fn id<'a>(self, ast: &Ast<'a, B>) -> Option<BindingIdentifier<B>> {
        let raw = unsafe { ast.nodes.data_unchecked(self.0.into_raw()).ts_function.id };
        (raw != u32::MAX).then(|| BindingIdentifier(NodeId::new(raw)))
    }
    #[inline]
    pub fn type_parameters<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterDeclaration<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeParameterDeclaration(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn this_param<'a>(self, ast: &Ast<'a, B>) -> Option<TsThisParameter<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsThisParameter(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn params<'a>(self, ast: &Ast<'a, B>) -> FormalParameters<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            FormalParameters(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn return_type<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_generator<'a>(self, ast: &mut Ast<'a, B>, generator: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | generator as u8;
    }
    #[inline]
    pub fn set_async<'a>(self, ast: &mut Ast<'a, B>, r#async: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (r#async as u8) << 1u8;
    }
    #[inline]
    pub fn set_declare<'a>(self, ast: &mut Ast<'a, B>, declare: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 251u8) | (declare as u8) << 2u8;
    }
    #[inline]
    pub fn set_id<'a>(self, ast: &mut Ast<'a, B>, id: Option<BindingIdentifier<B>>) {
        let field_val: u32 = id.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_function
                .id = field_val;
        }
    }
    #[inline]
    pub fn set_type_parameters<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_parameters)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_this_param<'a>(self, ast: &mut Ast<'a, B>, this_param: Option<TsThisParameter<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (this_param)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_params<'a>(self, ast: &mut Ast<'a, B>, params: FormalParameters<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (params).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_return_type<'a>(
        self,
        ast: &mut Ast<'a, B>,
        return_type: Option<TsTypeAnnotation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (return_type)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> TsMethodDefinition<B> {
    #[inline]
    pub fn kind<'a>(self, ast: &Ast<'a, B>) -> MethodDefinitionKind {
        unsafe {
            std::mem::transmute::<u8, MethodDefinitionKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 3u8,
            )
        }
    }
    #[inline]
    pub fn computed<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 2u8) & 1u8) != 0
    }
    #[inline]
    pub fn r#static<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 3u8) & 1u8) != 0
    }
    #[inline]
    pub fn r#override<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 4u8) & 1u8) != 0
    }
    #[inline]
    pub fn optional<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 5u8) & 1u8) != 0
    }
    #[inline]
    pub fn r#abstract<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 6u8) & 1u8) != 0
    }
    #[inline]
    pub fn accessibility<'a>(self, ast: &Ast<'a, B>) -> Accessibility {
        unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_definition
                .accessibility
        }
    }
    #[inline]
    pub fn decorators<'a>(self, ast: &Ast<'a, B>) -> SubRange<Decorator<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn key<'a>(self, ast: &Ast<'a, B>) -> PropertyKey<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            PropertyKey(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> TsFunction<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            TsFunction(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_kind<'a>(self, ast: &mut Ast<'a, B>, kind: MethodDefinitionKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 252u8) | kind as u8;
    }
    #[inline]
    pub fn set_computed<'a>(self, ast: &mut Ast<'a, B>, computed: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 251u8) | (computed as u8) << 2u8;
    }
    #[inline]
    pub fn set_static<'a>(self, ast: &mut Ast<'a, B>, r#static: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 247u8) | (r#static as u8) << 3u8;
    }
    #[inline]
    pub fn set_override<'a>(self, ast: &mut Ast<'a, B>, r#override: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 239u8) | (r#override as u8) << 4u8;
    }
    #[inline]
    pub fn set_optional<'a>(self, ast: &mut Ast<'a, B>, optional: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 223u8) | (optional as u8) << 5u8;
    }
    #[inline]
    pub fn set_abstract<'a>(self, ast: &mut Ast<'a, B>, r#abstract: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 191u8) | (r#abstract as u8) << 6u8;
    }
    #[inline]
    pub fn set_accessibility<'a>(self, ast: &mut Ast<'a, B>, accessibility: Accessibility) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_method_definition
                .accessibility = accessibility;
        }
    }
    #[inline]
    pub fn set_decorators<'a>(self, ast: &mut Ast<'a, B>, decorators: SubRange<Decorator<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (decorators).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_key<'a>(self, ast: &mut Ast<'a, B>, key: PropertyKey<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (key).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: TsFunction<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_definition
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (value).node_id().into_raw(),
            };
        }
    }
}
impl<B> TsTypeAnnotation<B> {
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_type_annotation
                    .type_annotation
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_type_annotation<'a>(self, ast: &mut Ast<'a, B>, type_annotation: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_annotation
                .type_annotation = TsType((type_annotation).0.into_raw());
        }
    }
}
impl<B> TsAnyKeyword<B> {}
impl<B> TsUnknownKeyword<B> {}
impl<B> TsNeverKeyword<B> {}
impl<B> TsVoidKeyword<B> {}
impl<B> TsNullKeyword<B> {}
impl<B> TsUndefinedKeyword<B> {}
impl<B> TsStringKeyword<B> {}
impl<B> TsNumberKeyword<B> {}
impl<B> TsBigIntKeyword<B> {}
impl<B> TsBooleanKeyword<B> {}
impl<B> TsSymbolKeyword<B> {}
impl<B> TsObjectKeyword<B> {}
impl<B> TsIntrinsicKeyword<B> {}
impl<B> TsThisType<B> {}
impl<B> TsTypeReference<B> {
    #[inline]
    pub fn type_name<'a>(self, ast: &Ast<'a, B>) -> TsTypeName<B> {
        TsTypeName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_type_reference
                    .type_name
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_arguments<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterInstantiation<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_reference
                .type_arguments
        };
        (raw != u32::MAX).then(|| TsTypeParameterInstantiation(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_type_name<'a>(self, ast: &mut Ast<'a, B>, type_name: TsTypeName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_reference
                .type_name = TsTypeName((type_name).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_arguments<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) {
        let field_val: u32 = type_arguments.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_reference
                .type_arguments = field_val;
        }
    }
}
impl<B> TsQualifiedName<B> {
    #[inline]
    pub fn left<'a>(self, ast: &Ast<'a, B>) -> TsQualifiedNameLeft<B> {
        TsQualifiedNameLeft(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_qualified_name
                    .left
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn right<'a>(self, ast: &Ast<'a, B>) -> IdentifierName<B> {
        IdentifierName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_qualified_name
                    .right
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_left<'a>(self, ast: &mut Ast<'a, B>, left: TsQualifiedNameLeft<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_qualified_name
                .left = TsQualifiedNameLeft((left).0.into_raw());
        }
    }
    #[inline]
    pub fn set_right<'a>(self, ast: &mut Ast<'a, B>, right: IdentifierName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_qualified_name
                .right = IdentifierName((right).0.into_raw());
        }
    }
}
impl<B> TsTypeQuery<B> {
    #[inline]
    pub fn expr_name<'a>(self, ast: &Ast<'a, B>) -> TsTypeQueryExprName<B> {
        TsTypeQueryExprName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_type_query
                    .expr_name
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_arguments<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterInstantiation<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_query
                .type_arguments
        };
        (raw != u32::MAX).then(|| TsTypeParameterInstantiation(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_expr_name<'a>(self, ast: &mut Ast<'a, B>, expr_name: TsTypeQueryExprName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_query
                .expr_name = TsTypeQueryExprName((expr_name).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_arguments<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) {
        let field_val: u32 = type_arguments.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_query
                .type_arguments = field_val;
        }
    }
}
impl<B> TsImportType<B> {
    #[inline]
    pub fn source<'a>(self, ast: &Ast<'a, B>) -> StringLiteral<B> {
        StringLiteral(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_import_type
                    .source
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn options<'a>(self, ast: &Ast<'a, B>) -> Option<Expr<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_import_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| Expr(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn qualifier<'a>(self, ast: &Ast<'a, B>) -> Option<TsImportTypeQualifier<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_import_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsImportTypeQualifier(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn type_arguments<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterInstantiation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_import_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeParameterInstantiation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_source<'a>(self, ast: &mut Ast<'a, B>, source: StringLiteral<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_import_type
                .source = StringLiteral((source).0.into_raw());
        }
    }
    #[inline]
    pub fn set_options<'a>(self, ast: &mut Ast<'a, B>, options: Option<Expr<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_import_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (options).map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_qualifier<'a>(
        self,
        ast: &mut Ast<'a, B>,
        qualifier: Option<TsImportTypeQualifier<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_import_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (qualifier)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_type_arguments<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_import_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_arguments)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> TsTypeParameter<B> {
    #[inline]
    pub fn r#in<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn out<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn r#const<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 2u8) & 1u8) != 0
    }
    #[inline]
    pub fn name<'a>(self, ast: &Ast<'a, B>) -> BindingIdentifier<B> {
        BindingIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_type_parameter
                    .name
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn constraint<'a>(self, ast: &Ast<'a, B>) -> Option<TsType<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_parameter
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsType(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn default<'a>(self, ast: &Ast<'a, B>) -> Option<TsType<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_parameter
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsType(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_in<'a>(self, ast: &mut Ast<'a, B>, r#in: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | r#in as u8;
    }
    #[inline]
    pub fn set_out<'a>(self, ast: &mut Ast<'a, B>, out: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (out as u8) << 1u8;
    }
    #[inline]
    pub fn set_const<'a>(self, ast: &mut Ast<'a, B>, r#const: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 251u8) | (r#const as u8) << 2u8;
    }
    #[inline]
    pub fn set_name<'a>(self, ast: &mut Ast<'a, B>, name: BindingIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_parameter
                .name = BindingIdentifier((name).0.into_raw());
        }
    }
    #[inline]
    pub fn set_constraint<'a>(self, ast: &mut Ast<'a, B>, constraint: Option<TsType<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_parameter
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (constraint)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_default<'a>(self, ast: &mut Ast<'a, B>, default: Option<TsType<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_parameter
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (default).map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> TsTypeParameterDeclaration<B> {
    #[inline]
    pub fn params<'a>(self, ast: &Ast<'a, B>) -> SubRange<TsTypeParameter<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_parameter_declaration
                .params
        })
        .rebrand()
    }
    #[inline]
    pub fn set_params<'a>(self, ast: &mut Ast<'a, B>, params: SubRange<TsTypeParameter<B>>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_parameter_declaration
                .params = (params).rebrand();
        }
    }
}
impl<B> TsTypeParameterInstantiation<B> {
    #[inline]
    pub fn params<'a>(self, ast: &Ast<'a, B>) -> SubRange<TsType<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_parameter_instantiation
                .params
        })
        .rebrand()
    }
    #[inline]
    pub fn set_params<'a>(self, ast: &mut Ast<'a, B>, params: SubRange<TsType<B>>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_parameter_instantiation
                .params = (params).rebrand();
        }
    }
}
impl<B> TsLiteralType<B> {
    #[inline]
    pub fn literal<'a>(self, ast: &Ast<'a, B>) -> TsLiteral<B> {
        TsLiteral(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_literal_type
                    .literal
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_literal<'a>(self, ast: &mut Ast<'a, B>, literal: TsLiteral<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_literal_type
                .literal = TsLiteral((literal).0.into_raw());
        }
    }
}
impl<B> TsTemplateLiteralType<B> {
    #[inline]
    pub fn quasis<'a>(self, ast: &Ast<'a, B>) -> SubRange<TemplateElement<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_template_literal_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn types<'a>(self, ast: &Ast<'a, B>) -> SubRange<TsType<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_template_literal_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_quasis<'a>(self, ast: &mut Ast<'a, B>, quasis: SubRange<TemplateElement<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_template_literal_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (quasis).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_types<'a>(self, ast: &mut Ast<'a, B>, types: SubRange<TsType<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_template_literal_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (types).rebrand(),
                },
            );
        }
    }
}
impl<B> TsArrayType<B> {
    #[inline]
    pub fn element_type<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_array_type
                    .element_type
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_element_type<'a>(self, ast: &mut Ast<'a, B>, element_type: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_array_type
                .element_type = TsType((element_type).0.into_raw());
        }
    }
}
impl<B> TsIndexedAccessType<B> {
    #[inline]
    pub fn object_type<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_indexed_access_type
                    .object_type
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn index_type<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_indexed_access_type
                    .index_type
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_object_type<'a>(self, ast: &mut Ast<'a, B>, object_type: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_indexed_access_type
                .object_type = TsType((object_type).0.into_raw());
        }
    }
    #[inline]
    pub fn set_index_type<'a>(self, ast: &mut Ast<'a, B>, index_type: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_indexed_access_type
                .index_type = TsType((index_type).0.into_raw());
        }
    }
}
impl<B> TsTupleType<B> {
    #[inline]
    pub fn element_types<'a>(self, ast: &Ast<'a, B>) -> SubRange<TsTupleElement<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_tuple_type
                .element_types
        })
        .rebrand()
    }
    #[inline]
    pub fn set_element_types<'a>(
        self,
        ast: &mut Ast<'a, B>,
        element_types: SubRange<TsTupleElement<B>>,
    ) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_tuple_type
                .element_types = (element_types).rebrand();
        }
    }
}
impl<B> TsNamedTupleMember<B> {
    #[inline]
    pub fn optional<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn label<'a>(self, ast: &Ast<'a, B>) -> IdentifierName<B> {
        IdentifierName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_named_tuple_member
                    .label
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn element_type<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_named_tuple_member
                    .element_type
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_optional<'a>(self, ast: &mut Ast<'a, B>, optional: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | optional as u8;
    }
    #[inline]
    pub fn set_label<'a>(self, ast: &mut Ast<'a, B>, label: IdentifierName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_named_tuple_member
                .label = IdentifierName((label).0.into_raw());
        }
    }
    #[inline]
    pub fn set_element_type<'a>(self, ast: &mut Ast<'a, B>, element_type: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_named_tuple_member
                .element_type = TsType((element_type).0.into_raw());
        }
    }
}
impl<B> TsOptionalType<B> {
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_optional_type
                    .type_annotation
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_type_annotation<'a>(self, ast: &mut Ast<'a, B>, type_annotation: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_optional_type
                .type_annotation = TsType((type_annotation).0.into_raw());
        }
    }
}
impl<B> TsRestType<B> {
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsTupleElement<B> {
        TsTupleElement(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_rest_type
                    .type_annotation
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_type_annotation<'a>(self, ast: &mut Ast<'a, B>, type_annotation: TsTupleElement<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_rest_type
                .type_annotation = TsTupleElement((type_annotation).0.into_raw());
        }
    }
}
impl<B> TsJsDocNullableType<B> {
    #[inline]
    pub fn postfix<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_js_doc_nullable_type
                    .type_annotation
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_postfix<'a>(self, ast: &mut Ast<'a, B>, postfix: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | postfix as u8;
    }
    #[inline]
    pub fn set_type_annotation<'a>(self, ast: &mut Ast<'a, B>, type_annotation: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_js_doc_nullable_type
                .type_annotation = TsType((type_annotation).0.into_raw());
        }
    }
}
impl<B> TsJsDocNonNullableType<B> {
    #[inline]
    pub fn postfix<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_js_doc_non_nullable_type
                    .type_annotation
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_postfix<'a>(self, ast: &mut Ast<'a, B>, postfix: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | postfix as u8;
    }
    #[inline]
    pub fn set_type_annotation<'a>(self, ast: &mut Ast<'a, B>, type_annotation: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_js_doc_non_nullable_type
                .type_annotation = TsType((type_annotation).0.into_raw());
        }
    }
}
impl<B> TsJsDocUnknownType<B> {}
impl<B> TsUnionType<B> {
    #[inline]
    pub fn types<'a>(self, ast: &Ast<'a, B>) -> SubRange<TsType<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_union_type
                .types
        })
        .rebrand()
    }
    #[inline]
    pub fn set_types<'a>(self, ast: &mut Ast<'a, B>, types: SubRange<TsType<B>>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_union_type
                .types = (types).rebrand();
        }
    }
}
impl<B> TsIntersectionType<B> {
    #[inline]
    pub fn types<'a>(self, ast: &Ast<'a, B>) -> SubRange<TsType<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_intersection_type
                .types
        })
        .rebrand()
    }
    #[inline]
    pub fn set_types<'a>(self, ast: &mut Ast<'a, B>, types: SubRange<TsType<B>>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_intersection_type
                .types = (types).rebrand();
        }
    }
}
impl<B> TsConditionalType<B> {
    #[inline]
    pub fn check_type<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_conditional_type
                    .check_type
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn extends_type<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_conditional_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            TsType(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn true_type<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_conditional_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            TsType(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn false_type<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_conditional_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            TsType(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_check_type<'a>(self, ast: &mut Ast<'a, B>, check_type: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_conditional_type
                .check_type = TsType((check_type).0.into_raw());
        }
    }
    #[inline]
    pub fn set_extends_type<'a>(self, ast: &mut Ast<'a, B>, extends_type: TsType<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_conditional_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (extends_type).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_true_type<'a>(self, ast: &mut Ast<'a, B>, true_type: TsType<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_conditional_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (true_type).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_false_type<'a>(self, ast: &mut Ast<'a, B>, false_type: TsType<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_conditional_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (false_type).node_id().into_raw(),
            };
        }
    }
}
impl<B> TsInferType<B> {
    #[inline]
    pub fn type_parameter<'a>(self, ast: &Ast<'a, B>) -> TsTypeParameter<B> {
        TsTypeParameter(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_infer_type
                    .type_parameter
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_type_parameter<'a>(self, ast: &mut Ast<'a, B>, type_parameter: TsTypeParameter<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_infer_type
                .type_parameter = TsTypeParameter((type_parameter).0.into_raw());
        }
    }
}
impl<B> TsTypeOperator<B> {
    #[inline]
    pub fn operator<'a>(self, ast: &Ast<'a, B>) -> TsTypeOperatorKind {
        unsafe {
            std::mem::transmute::<u8, TsTypeOperatorKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 3u8,
            )
        }
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_type_operator
                    .type_annotation
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_operator<'a>(self, ast: &mut Ast<'a, B>, operator: TsTypeOperatorKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 252u8) | operator as u8;
    }
    #[inline]
    pub fn set_type_annotation<'a>(self, ast: &mut Ast<'a, B>, type_annotation: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_operator
                .type_annotation = TsType((type_annotation).0.into_raw());
        }
    }
}
impl<B> TsParenthesizedType<B> {
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_parenthesized_type
                    .type_annotation
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_type_annotation<'a>(self, ast: &mut Ast<'a, B>, type_annotation: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_parenthesized_type
                .type_annotation = TsType((type_annotation).0.into_raw());
        }
    }
}
impl<B> TsFunctionType<B> {
    #[inline]
    pub fn type_parameters<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterDeclaration<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function_type
                .type_parameters
        };
        (raw != u32::MAX).then(|| TsTypeParameterDeclaration(NodeId::new(raw)))
    }
    #[inline]
    pub fn this_param<'a>(self, ast: &Ast<'a, B>) -> Option<TsThisParameter<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsThisParameter(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn params<'a>(self, ast: &Ast<'a, B>) -> FormalParameters<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            FormalParameters(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn return_type<'a>(self, ast: &Ast<'a, B>) -> TsTypeAnnotation<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            TsTypeAnnotation(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_type_parameters<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
    ) {
        let field_val: u32 = type_parameters.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_function_type
                .type_parameters = field_val;
        }
    }
    #[inline]
    pub fn set_this_param<'a>(self, ast: &mut Ast<'a, B>, this_param: Option<TsThisParameter<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (this_param)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_params<'a>(self, ast: &mut Ast<'a, B>, params: FormalParameters<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (params).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_return_type<'a>(self, ast: &mut Ast<'a, B>, return_type: TsTypeAnnotation<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_function_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (return_type).node_id().into_raw(),
            };
        }
    }
}
impl<B> TsConstructorType<B> {
    #[inline]
    pub fn r#abstract<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn type_parameters<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterDeclaration<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_constructor_type
                .type_parameters
        };
        (raw != u32::MAX).then(|| TsTypeParameterDeclaration(NodeId::new(raw)))
    }
    #[inline]
    pub fn params<'a>(self, ast: &Ast<'a, B>) -> FormalParameters<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_constructor_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            FormalParameters(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn return_type<'a>(self, ast: &Ast<'a, B>) -> TsTypeAnnotation<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_constructor_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            TsTypeAnnotation(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_abstract<'a>(self, ast: &mut Ast<'a, B>, r#abstract: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | r#abstract as u8;
    }
    #[inline]
    pub fn set_type_parameters<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
    ) {
        let field_val: u32 = type_parameters.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_constructor_type
                .type_parameters = field_val;
        }
    }
    #[inline]
    pub fn set_params<'a>(self, ast: &mut Ast<'a, B>, params: FormalParameters<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_constructor_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (params).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_return_type<'a>(self, ast: &mut Ast<'a, B>, return_type: TsTypeAnnotation<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_constructor_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (return_type).node_id().into_raw(),
            };
        }
    }
}
impl<B> TsTypePredicate<B> {
    #[inline]
    pub fn asserts<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn parameter_name<'a>(self, ast: &Ast<'a, B>) -> TsTypePredicateName<B> {
        TsTypePredicateName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_type_predicate
                    .parameter_name
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_predicate
                .type_annotation
        };
        (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_asserts<'a>(self, ast: &mut Ast<'a, B>, asserts: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | asserts as u8;
    }
    #[inline]
    pub fn set_parameter_name<'a>(
        self,
        ast: &mut Ast<'a, B>,
        parameter_name: TsTypePredicateName<B>,
    ) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_predicate
                .parameter_name = TsTypePredicateName((parameter_name).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_annotation<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
    ) {
        let field_val: u32 = type_annotation.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_predicate
                .type_annotation = field_val;
        }
    }
}
impl<B> TsTypeLiteral<B> {
    #[inline]
    pub fn members<'a>(self, ast: &Ast<'a, B>) -> SubRange<TsTypeElement<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_literal
                .members
        })
        .rebrand()
    }
    #[inline]
    pub fn set_members<'a>(self, ast: &mut Ast<'a, B>, members: SubRange<TsTypeElement<B>>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_literal
                .members = (members).rebrand();
        }
    }
}
impl<B> TsMappedType<B> {
    #[inline]
    pub fn optional<'a>(self, ast: &Ast<'a, B>) -> TsMappedTypeModifier {
        unsafe {
            std::mem::transmute::<u8, TsMappedTypeModifier>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 3u8,
            )
        }
    }
    #[inline]
    pub fn readonly<'a>(self, ast: &Ast<'a, B>) -> TsMappedTypeModifier {
        unsafe {
            std::mem::transmute::<u8, TsMappedTypeModifier>(
                (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 2u8) & 3u8,
            )
        }
    }
    #[inline]
    pub fn key<'a>(self, ast: &Ast<'a, B>) -> BindingIdentifier<B> {
        BindingIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_mapped_type
                    .key
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn constraint<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_mapped_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            TsType(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn name_type<'a>(self, ast: &Ast<'a, B>) -> Option<TsType<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_mapped_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsType(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> Option<TsType<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_mapped_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsType(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_optional<'a>(self, ast: &mut Ast<'a, B>, optional: TsMappedTypeModifier) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 252u8) | optional as u8;
    }
    #[inline]
    pub fn set_readonly<'a>(self, ast: &mut Ast<'a, B>, readonly: TsMappedTypeModifier) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 243u8) | (readonly as u8) << 2u8;
    }
    #[inline]
    pub fn set_key<'a>(self, ast: &mut Ast<'a, B>, key: BindingIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_mapped_type
                .key = BindingIdentifier((key).0.into_raw());
        }
    }
    #[inline]
    pub fn set_constraint<'a>(self, ast: &mut Ast<'a, B>, constraint: TsType<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_mapped_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (constraint).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_name_type<'a>(self, ast: &mut Ast<'a, B>, name_type: Option<TsType<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_mapped_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (name_type)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_type_annotation<'a>(self, ast: &mut Ast<'a, B>, type_annotation: Option<TsType<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_mapped_type
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_annotation)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> TsPropertySignature<B> {
    #[inline]
    pub fn computed<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn optional<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn readonly<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 2u8) & 1u8) != 0
    }
    #[inline]
    pub fn key<'a>(self, ast: &Ast<'a, B>) -> PropertyKey<B> {
        PropertyKey(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_property_signature
                    .key
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_property_signature
                .type_annotation
        };
        (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_computed<'a>(self, ast: &mut Ast<'a, B>, computed: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | computed as u8;
    }
    #[inline]
    pub fn set_optional<'a>(self, ast: &mut Ast<'a, B>, optional: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (optional as u8) << 1u8;
    }
    #[inline]
    pub fn set_readonly<'a>(self, ast: &mut Ast<'a, B>, readonly: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 251u8) | (readonly as u8) << 2u8;
    }
    #[inline]
    pub fn set_key<'a>(self, ast: &mut Ast<'a, B>, key: PropertyKey<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_property_signature
                .key = PropertyKey((key).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_annotation<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
    ) {
        let field_val: u32 = type_annotation.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_property_signature
                .type_annotation = field_val;
        }
    }
}
impl<B> TsMethodSignature<B> {
    #[inline]
    pub fn kind<'a>(self, ast: &Ast<'a, B>) -> TsMethodSignatureKind {
        unsafe {
            std::mem::transmute::<u8, TsMethodSignatureKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 3u8,
            )
        }
    }
    #[inline]
    pub fn computed<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 2u8) & 1u8) != 0
    }
    #[inline]
    pub fn optional<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 3u8) & 1u8) != 0
    }
    #[inline]
    pub fn key<'a>(self, ast: &Ast<'a, B>) -> PropertyKey<B> {
        PropertyKey(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_method_signature
                    .key
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_parameters<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterDeclaration<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_signature
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeParameterDeclaration(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn this_param<'a>(self, ast: &Ast<'a, B>) -> Option<TsThisParameter<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_signature
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsThisParameter(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn params<'a>(self, ast: &Ast<'a, B>) -> FormalParameters<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_signature
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            FormalParameters(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn return_type<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_signature
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_kind<'a>(self, ast: &mut Ast<'a, B>, kind: TsMethodSignatureKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 252u8) | kind as u8;
    }
    #[inline]
    pub fn set_computed<'a>(self, ast: &mut Ast<'a, B>, computed: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 251u8) | (computed as u8) << 2u8;
    }
    #[inline]
    pub fn set_optional<'a>(self, ast: &mut Ast<'a, B>, optional: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 247u8) | (optional as u8) << 3u8;
    }
    #[inline]
    pub fn set_key<'a>(self, ast: &mut Ast<'a, B>, key: PropertyKey<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_method_signature
                .key = PropertyKey((key).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_parameters<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_signature
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_parameters)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_this_param<'a>(self, ast: &mut Ast<'a, B>, this_param: Option<TsThisParameter<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_signature
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (this_param)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_params<'a>(self, ast: &mut Ast<'a, B>, params: FormalParameters<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_signature
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (params).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_return_type<'a>(
        self,
        ast: &mut Ast<'a, B>,
        return_type: Option<TsTypeAnnotation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_method_signature
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (return_type)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> TsCallSignatureDeclaration<B> {
    #[inline]
    pub fn type_parameters<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterDeclaration<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_call_signature_declaration
                .type_parameters
        };
        (raw != u32::MAX).then(|| TsTypeParameterDeclaration(NodeId::new(raw)))
    }
    #[inline]
    pub fn this_param<'a>(self, ast: &Ast<'a, B>) -> Option<TsThisParameter<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_call_signature_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsThisParameter(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn params<'a>(self, ast: &Ast<'a, B>) -> FormalParameters<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_call_signature_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            FormalParameters(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn return_type<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_call_signature_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_type_parameters<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
    ) {
        let field_val: u32 = type_parameters.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_call_signature_declaration
                .type_parameters = field_val;
        }
    }
    #[inline]
    pub fn set_this_param<'a>(self, ast: &mut Ast<'a, B>, this_param: Option<TsThisParameter<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_call_signature_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (this_param)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_params<'a>(self, ast: &mut Ast<'a, B>, params: FormalParameters<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_call_signature_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (params).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_return_type<'a>(
        self,
        ast: &mut Ast<'a, B>,
        return_type: Option<TsTypeAnnotation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_call_signature_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (return_type)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> TsConstructSignatureDeclaration<B> {
    #[inline]
    pub fn type_parameters<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterDeclaration<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_construct_signature_declaration
                .type_parameters
        };
        (raw != u32::MAX).then(|| TsTypeParameterDeclaration(NodeId::new(raw)))
    }
    #[inline]
    pub fn params<'a>(self, ast: &Ast<'a, B>) -> FormalParameters<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_construct_signature_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            FormalParameters(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn return_type<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_construct_signature_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_type_parameters<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
    ) {
        let field_val: u32 = type_parameters.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_construct_signature_declaration
                .type_parameters = field_val;
        }
    }
    #[inline]
    pub fn set_params<'a>(self, ast: &mut Ast<'a, B>, params: FormalParameters<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_construct_signature_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (params).node_id().into_raw(),
            };
        }
    }
    #[inline]
    pub fn set_return_type<'a>(
        self,
        ast: &mut Ast<'a, B>,
        return_type: Option<TsTypeAnnotation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_construct_signature_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (return_type)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> TsIndexSignature<B> {
    #[inline]
    pub fn readonly<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn r#static<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsTypeAnnotation<B> {
        TsTypeAnnotation(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_index_signature
                    .type_annotation
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn parameters<'a>(self, ast: &Ast<'a, B>) -> SubRange<TsIndexSignatureParameter<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_index_signature
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_readonly<'a>(self, ast: &mut Ast<'a, B>, readonly: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | readonly as u8;
    }
    #[inline]
    pub fn set_static<'a>(self, ast: &mut Ast<'a, B>, r#static: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (r#static as u8) << 1u8;
    }
    #[inline]
    pub fn set_type_annotation<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_annotation: TsTypeAnnotation<B>,
    ) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_index_signature
                .type_annotation = TsTypeAnnotation((type_annotation).0.into_raw());
        }
    }
    #[inline]
    pub fn set_parameters<'a>(
        self,
        ast: &mut Ast<'a, B>,
        parameters: SubRange<TsIndexSignatureParameter<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_index_signature
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (parameters).rebrand(),
                },
            );
        }
    }
}
impl<B> TsTypeAliasDeclaration<B> {
    #[inline]
    pub fn declare<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn id<'a>(self, ast: &Ast<'a, B>) -> BindingIdentifier<B> {
        BindingIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_type_alias_declaration
                    .id
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_parameters<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterDeclaration<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_alias_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeParameterDeclaration(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_alias_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            TsType(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_declare<'a>(self, ast: &mut Ast<'a, B>, declare: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | declare as u8;
    }
    #[inline]
    pub fn set_id<'a>(self, ast: &mut Ast<'a, B>, id: BindingIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_alias_declaration
                .id = BindingIdentifier((id).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_parameters<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_alias_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_parameters)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_type_annotation<'a>(self, ast: &mut Ast<'a, B>, type_annotation: TsType<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_type_alias_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (type_annotation).node_id().into_raw(),
            };
        }
    }
}
impl<B> TsInterfaceDeclaration<B> {
    #[inline]
    pub fn declare<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn id<'a>(self, ast: &Ast<'a, B>) -> BindingIdentifier<B> {
        BindingIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_interface_declaration
                    .id
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_parameters<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterDeclaration<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_interface_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeParameterDeclaration(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn extends<'a>(self, ast: &Ast<'a, B>) -> SubRange<TsInterfaceHeritage<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_interface_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> TsInterfaceBody<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_interface_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            TsInterfaceBody(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_declare<'a>(self, ast: &mut Ast<'a, B>, declare: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | declare as u8;
    }
    #[inline]
    pub fn set_id<'a>(self, ast: &mut Ast<'a, B>, id: BindingIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_interface_declaration
                .id = BindingIdentifier((id).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_parameters<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_interface_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_parameters)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_extends<'a>(self, ast: &mut Ast<'a, B>, extends: SubRange<TsInterfaceHeritage<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_interface_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (extends).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: TsInterfaceBody<B>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_interface_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(3usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (body).node_id().into_raw(),
            };
        }
    }
}
impl<B> TsInterfaceBody<B> {
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> SubRange<TsTypeElement<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_interface_body
                .body
        })
        .rebrand()
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: SubRange<TsTypeElement<B>>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_interface_body
                .body = (body).rebrand();
        }
    }
}
impl<B> TsInterfaceHeritage<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_interface_heritage
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_arguments<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterInstantiation<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_interface_heritage
                .type_arguments
        };
        (raw != u32::MAX).then(|| TsTypeParameterInstantiation(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_interface_heritage
                .expression = Expr((expression).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_arguments<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) {
        let field_val: u32 = type_arguments.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_interface_heritage
                .type_arguments = field_val;
        }
    }
}
impl<B> TsClassImplements<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_class_implements
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_arguments<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterInstantiation<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_class_implements
                .type_arguments
        };
        (raw != u32::MAX).then(|| TsTypeParameterInstantiation(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_class_implements
                .expression = Expr((expression).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_arguments<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) {
        let field_val: u32 = type_arguments.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_class_implements
                .type_arguments = field_val;
        }
    }
}
impl<B> TsEnumDeclaration<B> {
    #[inline]
    pub fn is_const<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn declare<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn id<'a>(self, ast: &Ast<'a, B>) -> BindingIdentifier<B> {
        BindingIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_enum_declaration
                    .id
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> TsEnumBody<B> {
        TsEnumBody(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_enum_declaration
                    .body
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_is_const<'a>(self, ast: &mut Ast<'a, B>, is_const: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | is_const as u8;
    }
    #[inline]
    pub fn set_declare<'a>(self, ast: &mut Ast<'a, B>, declare: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (declare as u8) << 1u8;
    }
    #[inline]
    pub fn set_id<'a>(self, ast: &mut Ast<'a, B>, id: BindingIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_enum_declaration
                .id = BindingIdentifier((id).0.into_raw());
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: TsEnumBody<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_enum_declaration
                .body = TsEnumBody((body).0.into_raw());
        }
    }
}
impl<B> TsEnumBody<B> {
    #[inline]
    pub fn members<'a>(self, ast: &Ast<'a, B>) -> SubRange<TsEnumMember<B>> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_enum_body
                .members
        })
        .rebrand()
    }
    #[inline]
    pub fn set_members<'a>(self, ast: &mut Ast<'a, B>, members: SubRange<TsEnumMember<B>>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_enum_body
                .members = (members).rebrand();
        }
    }
}
impl<B> TsEnumMember<B> {
    #[inline]
    pub fn computed<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn id<'a>(self, ast: &Ast<'a, B>) -> TsEnumMemberName<B> {
        TsEnumMemberName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_enum_member
                    .id
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn initializer<'a>(self, ast: &Ast<'a, B>) -> Option<Expr<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_enum_member
                .initializer
        };
        (raw != u32::MAX).then(|| Expr(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_computed<'a>(self, ast: &mut Ast<'a, B>, computed: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | computed as u8;
    }
    #[inline]
    pub fn set_id<'a>(self, ast: &mut Ast<'a, B>, id: TsEnumMemberName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_enum_member
                .id = TsEnumMemberName((id).0.into_raw());
        }
    }
    #[inline]
    pub fn set_initializer<'a>(self, ast: &mut Ast<'a, B>, initializer: Option<Expr<B>>) {
        let field_val: u32 = initializer.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_enum_member
                .initializer = field_val;
        }
    }
}
impl<B> TsModuleDeclaration<B> {
    #[inline]
    pub fn kind<'a>(self, ast: &Ast<'a, B>) -> TsModuleDeclarationKind {
        unsafe {
            std::mem::transmute::<u8, TsModuleDeclarationKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8,
            )
        }
    }
    #[inline]
    pub fn declare<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn id<'a>(self, ast: &Ast<'a, B>) -> TsModuleName<B> {
        TsModuleName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_module_declaration
                    .id
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn attributes<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeLiteral<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_module_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeLiteral(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> Option<TsModuleBody<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_module_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsModuleBody(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_kind<'a>(self, ast: &mut Ast<'a, B>, kind: TsModuleDeclarationKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | kind as u8;
    }
    #[inline]
    pub fn set_declare<'a>(self, ast: &mut Ast<'a, B>, declare: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (declare as u8) << 1u8;
    }
    #[inline]
    pub fn set_id<'a>(self, ast: &mut Ast<'a, B>, id: TsModuleName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_module_declaration
                .id = TsModuleName((id).0.into_raw());
        }
    }
    #[inline]
    pub fn set_attributes<'a>(self, ast: &mut Ast<'a, B>, attributes: Option<TsTypeLiteral<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_module_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (attributes)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: Option<TsModuleBody<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_module_declaration
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (body).map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> TsModuleBlock<B> {
    #[inline]
    pub fn directives<'a>(self, ast: &Ast<'a, B>) -> SubRange<Directive<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_module_block
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> SubRange<Stmt<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_module_block
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_directives<'a>(self, ast: &mut Ast<'a, B>, directives: SubRange<Directive<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_module_block
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (directives).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: SubRange<Stmt<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_module_block
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (body).rebrand(),
                },
            );
        }
    }
}
impl<B> TsGlobalDeclaration<B> {
    #[inline]
    pub fn declare<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn id<'a>(self, ast: &Ast<'a, B>) -> IdentifierName<B> {
        IdentifierName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_global_declaration
                    .id
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn body<'a>(self, ast: &Ast<'a, B>) -> TsModuleBlock<B> {
        TsModuleBlock(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_global_declaration
                    .body
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_declare<'a>(self, ast: &mut Ast<'a, B>, declare: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | declare as u8;
    }
    #[inline]
    pub fn set_id<'a>(self, ast: &mut Ast<'a, B>, id: IdentifierName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_global_declaration
                .id = IdentifierName((id).0.into_raw());
        }
    }
    #[inline]
    pub fn set_body<'a>(self, ast: &mut Ast<'a, B>, body: TsModuleBlock<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_global_declaration
                .body = TsModuleBlock((body).0.into_raw());
        }
    }
}
impl<B> TsParameterProperty<B> {
    #[inline]
    pub fn r#override<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn readonly<'a>(self, ast: &Ast<'a, B>) -> bool {
        ((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 1u8) & 1u8) != 0
    }
    #[inline]
    pub fn accessibility<'a>(self, ast: &Ast<'a, B>) -> Accessibility {
        unsafe {
            std::mem::transmute::<u8, Accessibility>(
                (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> 2u8) & 3u8,
            )
        }
    }
    #[inline]
    pub fn parameter<'a>(self, ast: &Ast<'a, B>) -> FormalParameter<B> {
        FormalParameter(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_parameter_property
                    .parameter
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn decorators<'a>(self, ast: &Ast<'a, B>) -> SubRange<Decorator<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_parameter_property
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_override<'a>(self, ast: &mut Ast<'a, B>, r#override: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | r#override as u8;
    }
    #[inline]
    pub fn set_readonly<'a>(self, ast: &mut Ast<'a, B>, readonly: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 253u8) | (readonly as u8) << 1u8;
    }
    #[inline]
    pub fn set_accessibility<'a>(self, ast: &mut Ast<'a, B>, accessibility: Accessibility) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 243u8) | (accessibility as u8) << 2u8;
    }
    #[inline]
    pub fn set_parameter<'a>(self, ast: &mut Ast<'a, B>, parameter: FormalParameter<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_parameter_property
                .parameter = FormalParameter((parameter).0.into_raw());
        }
    }
    #[inline]
    pub fn set_decorators<'a>(self, ast: &mut Ast<'a, B>, decorators: SubRange<Decorator<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_parameter_property
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (decorators).rebrand(),
                },
            );
        }
    }
}
impl<B> TsThisParameter<B> {
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeAnnotation<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .ts_this_parameter
                .type_annotation
        };
        (raw != u32::MAX).then(|| TsTypeAnnotation(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_type_annotation<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
    ) {
        let field_val: u32 = type_annotation.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_this_parameter
                .type_annotation = field_val;
        }
    }
}
impl<B> TsAsExpression<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_as_expression
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_as_expression
                    .type_annotation
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_as_expression
                .expression = Expr((expression).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_annotation<'a>(self, ast: &mut Ast<'a, B>, type_annotation: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_as_expression
                .type_annotation = TsType((type_annotation).0.into_raw());
        }
    }
}
impl<B> TsSatisfiesExpression<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_satisfies_expression
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_satisfies_expression
                    .type_annotation
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_satisfies_expression
                .expression = Expr((expression).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_annotation<'a>(self, ast: &mut Ast<'a, B>, type_annotation: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_satisfies_expression
                .type_annotation = TsType((type_annotation).0.into_raw());
        }
    }
}
impl<B> TsTypeAssertion<B> {
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsType<B> {
        TsType(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_type_assertion
                    .type_annotation
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_type_assertion
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_type_annotation<'a>(self, ast: &mut Ast<'a, B>, type_annotation: TsType<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_assertion
                .type_annotation = TsType((type_annotation).0.into_raw());
        }
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_type_assertion
                .expression = Expr((expression).0.into_raw());
        }
    }
}
impl<B> TsNonNullExpression<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_non_null_expression
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_non_null_expression
                .expression = Expr((expression).0.into_raw());
        }
    }
}
impl<B> TsInstantiationExpression<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_instantiation_expression
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_arguments<'a>(self, ast: &Ast<'a, B>) -> TsTypeParameterInstantiation<B> {
        TsTypeParameterInstantiation(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_instantiation_expression
                    .type_arguments
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_instantiation_expression
                .expression = Expr((expression).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_arguments<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_arguments: TsTypeParameterInstantiation<B>,
    ) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_instantiation_expression
                .type_arguments = TsTypeParameterInstantiation((type_arguments).0.into_raw());
        }
    }
}
impl<B> TsExportAssignment<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_export_assignment
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_export_assignment
                .expression = Expr((expression).0.into_raw());
        }
    }
}
impl<B> TsNamespaceExportDeclaration<B> {
    #[inline]
    pub fn id<'a>(self, ast: &Ast<'a, B>) -> IdentifierName<B> {
        IdentifierName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_namespace_export_declaration
                    .id
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_id<'a>(self, ast: &mut Ast<'a, B>, id: IdentifierName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_namespace_export_declaration
                .id = IdentifierName((id).0.into_raw());
        }
    }
}
impl<B> TsImportEqualsDeclaration<B> {
    #[inline]
    pub fn import_kind<'a>(self, ast: &Ast<'a, B>) -> ImportOrExportKind {
        unsafe {
            std::mem::transmute::<u8, ImportOrExportKind>(
                unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8,
            )
        }
    }
    #[inline]
    pub fn id<'a>(self, ast: &Ast<'a, B>) -> BindingIdentifier<B> {
        BindingIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_import_equals_declaration
                    .id
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn module_reference<'a>(self, ast: &Ast<'a, B>) -> TsModuleReference<B> {
        TsModuleReference(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_import_equals_declaration
                    .module_reference
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_import_kind<'a>(self, ast: &mut Ast<'a, B>, import_kind: ImportOrExportKind) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | import_kind as u8;
    }
    #[inline]
    pub fn set_id<'a>(self, ast: &mut Ast<'a, B>, id: BindingIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_import_equals_declaration
                .id = BindingIdentifier((id).0.into_raw());
        }
    }
    #[inline]
    pub fn set_module_reference<'a>(
        self,
        ast: &mut Ast<'a, B>,
        module_reference: TsModuleReference<B>,
    ) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_import_equals_declaration
                .module_reference = TsModuleReference((module_reference).0.into_raw());
        }
    }
}
impl<B> TsExternalModuleReference<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> StringLiteral<B> {
        StringLiteral(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_external_module_reference
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: StringLiteral<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_external_module_reference
                .expression = StringLiteral((expression).0.into_raw());
        }
    }
}
impl<B> TsIndexSignatureParameter<B> {
    #[inline]
    pub fn name<'a>(self, ast: &Ast<'a, B>) -> BindingIdentifier<B> {
        BindingIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_index_signature_parameter
                    .name
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_annotation<'a>(self, ast: &Ast<'a, B>) -> TsTypeAnnotation<B> {
        TsTypeAnnotation(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .ts_index_signature_parameter
                    .type_annotation
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_name<'a>(self, ast: &mut Ast<'a, B>, name: BindingIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_index_signature_parameter
                .name = BindingIdentifier((name).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_annotation<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_annotation: TsTypeAnnotation<B>,
    ) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .ts_index_signature_parameter
                .type_annotation = TsTypeAnnotation((type_annotation).0.into_raw());
        }
    }
}
impl<B> JsxElement<B> {
    #[inline]
    pub fn opening_element<'a>(self, ast: &Ast<'a, B>) -> JsxOpeningElement<B> {
        JsxOpeningElement(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .jsx_element
                    .opening_element
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn children<'a>(self, ast: &Ast<'a, B>) -> SubRange<JsxChild<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_element
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn closing_element<'a>(self, ast: &Ast<'a, B>) -> Option<JsxClosingElement<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_element
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| JsxClosingElement(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn set_opening_element<'a>(
        self,
        ast: &mut Ast<'a, B>,
        opening_element: JsxOpeningElement<B>,
    ) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_element
                .opening_element = JsxOpeningElement((opening_element).0.into_raw());
        }
    }
    #[inline]
    pub fn set_children<'a>(self, ast: &mut Ast<'a, B>, children: SubRange<JsxChild<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_element
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (children).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_closing_element<'a>(
        self,
        ast: &mut Ast<'a, B>,
        closing_element: Option<JsxClosingElement<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_element
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (closing_element)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
}
impl<B> JsxOpeningElement<B> {
    #[inline]
    pub fn self_closing<'a>(self, ast: &Ast<'a, B>) -> bool {
        (unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & 1u8) != 0
    }
    #[inline]
    pub fn name<'a>(self, ast: &Ast<'a, B>) -> JsxElementName<B> {
        JsxElementName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .jsx_opening_element
                    .name
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn type_arguments<'a>(self, ast: &Ast<'a, B>) -> Option<TsTypeParameterInstantiation<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_opening_element
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            {
                let raw = (ast.extra_data.get_unchecked(offset)).optional_node_id;
                (raw != u32::MAX).then(|| TsTypeParameterInstantiation(NodeId::new(raw)))
            }
        }
    }
    #[inline]
    pub fn attributes<'a>(self, ast: &Ast<'a, B>) -> SubRange<JsxAttributeItem<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_opening_element
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn set_self_closing<'a>(self, ast: &mut Ast<'a, B>, self_closing: bool) {
        let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
        *slot = (*slot & 254u8) | self_closing as u8;
    }
    #[inline]
    pub fn set_name<'a>(self, ast: &mut Ast<'a, B>, name: JsxElementName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_opening_element
                .name = JsxElementName((name).0.into_raw());
        }
    }
    #[inline]
    pub fn set_type_arguments<'a>(
        self,
        ast: &mut Ast<'a, B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_opening_element
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                optional_node_id: (type_arguments)
                    .map_or(u32::MAX, |node| node.node_id().index() as u32),
            };
        }
    }
    #[inline]
    pub fn set_attributes<'a>(
        self,
        ast: &mut Ast<'a, B>,
        attributes: SubRange<JsxAttributeItem<B>>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_opening_element
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(1usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (attributes).rebrand(),
                },
            );
        }
    }
}
impl<B> JsxClosingElement<B> {
    #[inline]
    pub fn name<'a>(self, ast: &Ast<'a, B>) -> JsxElementName<B> {
        JsxElementName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .jsx_closing_element
                    .name
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_name<'a>(self, ast: &mut Ast<'a, B>, name: JsxElementName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_closing_element
                .name = JsxElementName((name).0.into_raw());
        }
    }
}
impl<B> JsxFragment<B> {
    #[inline]
    pub fn opening_fragment<'a>(self, ast: &Ast<'a, B>) -> JsxOpeningFragment<B> {
        JsxOpeningFragment(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .jsx_fragment
                    .opening_fragment
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn children<'a>(self, ast: &Ast<'a, B>) -> SubRange<JsxChild<B>> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_fragment
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe { (ast.read_extra_data(offset)).sub_range.rebrand() }
    }
    #[inline]
    pub fn closing_fragment<'a>(self, ast: &Ast<'a, B>) -> JsxClosingFragment<B> {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_fragment
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            JsxClosingFragment(NodeId::new(
                (ast.extra_data.get_unchecked(offset)).node_id.raw(),
            ))
        }
    }
    #[inline]
    pub fn set_opening_fragment<'a>(
        self,
        ast: &mut Ast<'a, B>,
        opening_fragment: JsxOpeningFragment<B>,
    ) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_fragment
                .opening_fragment = JsxOpeningFragment((opening_fragment).0.into_raw());
        }
    }
    #[inline]
    pub fn set_children<'a>(self, ast: &mut Ast<'a, B>, children: SubRange<JsxChild<B>>) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_fragment
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(0usize) };
        debug_assert!(offset + 2usize <= ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            ast.write_extra_data(
                offset,
                ExtraData {
                    sub_range: (children).rebrand(),
                },
            );
        }
    }
    #[inline]
    pub fn set_closing_fragment<'a>(
        self,
        ast: &mut Ast<'a, B>,
        closing_fragment: JsxClosingFragment<B>,
    ) {
        let start = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_fragment
                .extra_data_start
                .index()
        };
        let offset = unsafe { start.unchecked_add(2usize) };
        debug_assert!(offset < ast.extra_data.len());
        let offset = ExtraDataId::from_usize_unchecked(offset);
        unsafe {
            *ast.extra_data.get_unchecked_mut(offset) = ExtraDataUnit {
                node_id: (closing_fragment).node_id().into_raw(),
            };
        }
    }
}
impl<B> JsxOpeningFragment<B> {}
impl<B> JsxClosingFragment<B> {}
impl<B> JsxIdentifier<B> {
    #[inline]
    pub fn name<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        (unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_identifier
                .name
        })
        .rebrand()
    }
    #[inline]
    pub fn set_name<'a>(self, ast: &mut Ast<'a, B>, name: AstUtf8<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_identifier
                .name = (name).rebrand();
        }
    }
}
impl<B> JsxNamespacedName<B> {
    #[inline]
    pub fn namespace<'a>(self, ast: &Ast<'a, B>) -> JsxIdentifier<B> {
        JsxIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .jsx_namespaced_name
                    .namespace
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn name<'a>(self, ast: &Ast<'a, B>) -> JsxIdentifier<B> {
        JsxIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .jsx_namespaced_name
                    .name
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_namespace<'a>(self, ast: &mut Ast<'a, B>, namespace: JsxIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_namespaced_name
                .namespace = JsxIdentifier((namespace).0.into_raw());
        }
    }
    #[inline]
    pub fn set_name<'a>(self, ast: &mut Ast<'a, B>, name: JsxIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_namespaced_name
                .name = JsxIdentifier((name).0.into_raw());
        }
    }
}
impl<B> JsxMemberExpression<B> {
    #[inline]
    pub fn object<'a>(self, ast: &Ast<'a, B>) -> JsxMemberExpressionObject<B> {
        JsxMemberExpressionObject(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .jsx_member_expression
                    .object
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn property<'a>(self, ast: &Ast<'a, B>) -> JsxIdentifier<B> {
        JsxIdentifier(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .jsx_member_expression
                    .property
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_object<'a>(self, ast: &mut Ast<'a, B>, object: JsxMemberExpressionObject<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_member_expression
                .object = JsxMemberExpressionObject((object).0.into_raw());
        }
    }
    #[inline]
    pub fn set_property<'a>(self, ast: &mut Ast<'a, B>, property: JsxIdentifier<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_member_expression
                .property = JsxIdentifier((property).0.into_raw());
        }
    }
}
impl<B> JsxAttribute<B> {
    #[inline]
    pub fn name<'a>(self, ast: &Ast<'a, B>) -> JsxAttributeName<B> {
        JsxAttributeName(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .jsx_attribute
                    .name
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> Option<JsxAttributeValue<B>> {
        let raw = unsafe {
            ast.nodes
                .data_unchecked(self.0.into_raw())
                .jsx_attribute
                .value
        };
        (raw != u32::MAX).then(|| JsxAttributeValue(NodeId::new(raw)))
    }
    #[inline]
    pub fn set_name<'a>(self, ast: &mut Ast<'a, B>, name: JsxAttributeName<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_attribute
                .name = JsxAttributeName((name).0.into_raw());
        }
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: Option<JsxAttributeValue<B>>) {
        let field_val: u32 = value.map_or(u32::MAX, |node| node.node_id().index() as u32);
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_attribute
                .value = field_val;
        }
    }
}
impl<B> JsxSpreadAttribute<B> {
    #[inline]
    pub fn argument<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .jsx_spread_attribute
                    .argument
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_argument<'a>(self, ast: &mut Ast<'a, B>, argument: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_spread_attribute
                .argument = Expr((argument).0.into_raw());
        }
    }
}
impl<B> JsxExpressionContainer<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> JsxExpression<B> {
        JsxExpression(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .jsx_expression_container
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: JsxExpression<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_expression_container
                .expression = JsxExpression((expression).0.into_raw());
        }
    }
}
impl<B> JsxEmptyExpression<B> {}
impl<B> JsxText<B> {
    #[inline]
    pub fn value<'a>(self, ast: &Ast<'a, B>) -> AstUtf8<B> {
        (unsafe { ast.nodes.data_unchecked(self.0.into_raw()).jsx_text.value }).rebrand()
    }
    #[inline]
    pub fn set_value<'a>(self, ast: &mut Ast<'a, B>, value: AstUtf8<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_text
                .value = (value).rebrand();
        }
    }
}
impl<B> JsxSpreadChild<B> {
    #[inline]
    pub fn expression<'a>(self, ast: &Ast<'a, B>) -> Expr<B> {
        Expr(NodeId::new(
            (unsafe {
                ast.nodes
                    .data_unchecked(self.0.into_raw())
                    .jsx_spread_child
                    .expression
            })
            .0
            .raw(),
        ))
    }
    #[inline]
    pub fn set_expression<'a>(self, ast: &mut Ast<'a, B>, expression: Expr<B>) {
        unsafe {
            ast.nodes
                .data_mut_unchecked(self.0.into_raw())
                .jsx_spread_child
                .expression = Expr((expression).0.into_raw());
        }
    }
}
