use std::borrow::Cow;

use crate::Span;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(u8)]
pub enum Severity {
    Error = 0,
    Warning = 1,
    Hint = 2,
    Info = 3,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Hint => "hint",
            Self::Info => "info",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Label {
    pub span: Span,
    pub message: Cow<'static, str>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: Cow<'static, str>,
    pub span: Span,
    pub help: Option<Cow<'static, str>>,
    pub labels: Vec<Label>,
}

impl Diagnostic {
    pub fn error(message: &'static str, span: Span) -> Self {
        Self {
            severity: Severity::Error,
            message: Cow::Borrowed(message),
            span,
            help: None,
            labels: Vec::new(),
        }
    }
}
