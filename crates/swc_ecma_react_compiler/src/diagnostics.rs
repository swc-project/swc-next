// Copyright (c) Meta Platforms, Inc. and affiliates.
//
// This source code is licensed under the MIT license found in the
// LICENSE file in the root directory of this source tree.

use react_compiler::entrypoint::compile_result::{
    CompileResult, CompilerErrorDetailInfo, CompilerErrorInfo, CompilerErrorItemInfo, LoggerEvent,
    LoggerPosition, LoggerSourceLocation,
};
use serde::Serialize;

#[derive(Debug, Clone)]
pub enum Severity {
    Error,
    Warning,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticSeverity {
    Error,
    Warning,
}

impl From<&Severity> for DiagnosticSeverity {
    fn from(value: &Severity) -> Self {
        match value {
            Severity::Error => Self::Error,
            Severity::Warning => Self::Warning,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticPosition {
    pub line: u32,
    pub column: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticLocation {
    pub start: DiagnosticPosition,
    pub end: DiagnosticPosition,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identifier_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticDetail {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loc: Option<DiagnosticLocation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DiagnosticMessage {
    pub severity: Severity,
    pub message: String,
    pub span: Option<(u32, u32)>,
    pub rule_id: Option<String>,
    pub category: Option<String>,
    pub reason: Option<String>,
    pub description: Option<String>,
    pub loc: Option<DiagnosticLocation>,
    pub details: Vec<DiagnosticDetail>,
}

/// Convert a [`CompileResult`] into SWC-facing diagnostics.
#[must_use]
pub fn compile_result_to_diagnostics(
    result: &CompileResult,
    emit_success_error_diagnostics: bool,
) -> Vec<DiagnosticMessage> {
    let mut diagnostics = Vec::new();

    match result {
        CompileResult::Success { events, .. } => {
            for event in events {
                if let Some(diag) = event_to_diagnostic(event, !emit_success_error_diagnostics) {
                    diagnostics.push(diag);
                }
            }
        }
        CompileResult::Error { error, events, .. } => {
            // Add the main error
            diagnostics.push(error_info_to_diagnostic(error));

            // Process logger events from failed compilation
            for event in events {
                if let Some(diag) = event_to_diagnostic(event, false) {
                    diagnostics.push(diag);
                }
            }
        }
    }

    diagnostics
}

fn error_info_to_diagnostic(error: &CompilerErrorInfo) -> DiagnosticMessage {
    let mut message = format!("[ReactCompiler] {}", error.reason);
    if let Some(description) = &error.description {
        message.push_str(": ");
        message.push_str(description);
    }

    DiagnosticMessage {
        severity: Severity::Error,
        message,
        span: None,
        rule_id: None,
        category: None,
        reason: Some(error.reason.clone()),
        description: error.description.clone(),
        loc: None,
        details: Vec::new(),
    }
}

fn error_detail_to_diagnostic(
    detail: &CompilerErrorDetailInfo,
    fn_loc: Option<&LoggerSourceLocation>,
    suppress_error_diagnostics: bool,
) -> Option<DiagnosticMessage> {
    let message = if let Some(description) = &detail.description {
        format!(
            "[ReactCompiler] {}: {}. {}",
            detail.category, detail.reason, description
        )
    } else {
        format!("[ReactCompiler] {}: {}", detail.category, detail.reason)
    };

    // This is React Compiler's display severity for the diagnostic detail.
    // Fatal transform errors are represented separately by
    // `CompileResult::Error`.
    let severity = match detail.severity.as_str() {
        "Off" => return None,
        "Error" if suppress_error_diagnostics => return None,
        "Error" => Severity::Error,
        // `Warning`, `Hint`, and any unknown future value surface as warnings.
        _ => Severity::Warning,
    };

    Some(DiagnosticMessage {
        severity,
        message,
        span: primary_location(detail, fn_loc)
            .and_then(|loc| Some((loc.start.index?, loc.end.index?))),
        rule_id: rule_id_for_category(&detail.category).map(str::to_string),
        category: Some(detail.category.clone()),
        reason: Some(detail.reason.clone()),
        description: detail.description.clone(),
        loc: primary_location(detail, fn_loc).map(Into::into),
        details: detail
            .details
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(Into::into)
            .collect(),
    })
}

fn event_to_diagnostic(
    event: &LoggerEvent,
    suppress_error_diagnostics: bool,
) -> Option<DiagnosticMessage> {
    match event {
        LoggerEvent::CompileSuccess { .. } | LoggerEvent::CompileSkip { .. } => None,
        LoggerEvent::CompileError { detail, fn_loc } => {
            error_detail_to_diagnostic(detail, fn_loc.as_ref(), suppress_error_diagnostics)
        }
        LoggerEvent::CompileErrorWithLoc { detail, fn_loc } => {
            error_detail_to_diagnostic(detail, Some(fn_loc), suppress_error_diagnostics)
        }
        LoggerEvent::CompileUnexpectedThrow { .. } | LoggerEvent::PipelineError { .. }
            if suppress_error_diagnostics =>
        {
            None
        }
        LoggerEvent::CompileUnexpectedThrow { data, .. } => Some(DiagnosticMessage {
            severity: Severity::Error,
            message: format!("[ReactCompiler] Unexpected error: {data}"),
            span: None,
            rule_id: None,
            category: None,
            reason: Some("Unexpected error".into()),
            description: Some(data.clone()),
            loc: None,
            details: Vec::new(),
        }),
        LoggerEvent::PipelineError { data, .. } => Some(DiagnosticMessage {
            severity: Severity::Error,
            message: format!("[ReactCompiler] Pipeline error: {data}"),
            span: None,
            rule_id: None,
            category: None,
            reason: Some("Pipeline error".into()),
            description: Some(data.clone()),
            loc: None,
            details: Vec::new(),
        }),
    }
}

fn primary_location<'a>(
    detail: &'a CompilerErrorDetailInfo,
    fn_loc: Option<&'a LoggerSourceLocation>,
) -> Option<&'a LoggerSourceLocation> {
    detail
        .details
        .as_deref()
        .and_then(|details| {
            details
                .iter()
                .find(|detail| detail.kind == "error")
                .and_then(|detail| detail.loc.as_ref())
        })
        .or(detail.loc.as_ref())
        .or(fn_loc)
}

fn rule_id_for_category(category: &str) -> Option<&'static str> {
    Some(match category {
        "CapitalizedCalls" => "capitalized-calls",
        "Config" => "config",
        "EffectDependencies" => "memoized-effect-dependencies",
        "EffectExhaustiveDependencies" => "exhaustive-effect-dependencies",
        "EffectDerivationsOfState" => "no-deriving-state-in-effects",
        "EffectSetState" => "set-state-in-effect",
        "ErrorBoundaries" => "error-boundaries",
        "FBT" => "fbt",
        "Gating" => "gating",
        "Globals" => "globals",
        "Hooks" => "hooks",
        "Immutability" => "immutability",
        "Invariant" => "invariant",
        "PreserveManualMemo" => "preserve-manual-memoization",
        "Purity" => "purity",
        "Refs" => "refs",
        "RenderSetState" => "set-state-in-render",
        "StaticComponents" => "static-components",
        "Suppression" => "rule-suppression",
        "Syntax" => "syntax",
        "Todo" => "todo",
        "UnsupportedSyntax" => "unsupported-syntax",
        "UseMemo" => "use-memo",
        "VoidUseMemo" => "void-use-memo",
        "MemoDependencies" => "memo-dependencies",
        "IncompatibleLibrary" => "incompatible-library",
        _ => return None,
    })
}

impl From<&LoggerPosition> for DiagnosticPosition {
    fn from(value: &LoggerPosition) -> Self {
        Self {
            line: value.line,
            column: value.column,
            index: value.index,
        }
    }
}

impl From<&LoggerSourceLocation> for DiagnosticLocation {
    fn from(value: &LoggerSourceLocation) -> Self {
        Self {
            start: (&value.start).into(),
            end: (&value.end).into(),
            filename: value.filename.clone(),
            identifier_name: value.identifier_name.clone(),
        }
    }
}

impl From<&CompilerErrorItemInfo> for DiagnosticDetail {
    fn from(value: &CompilerErrorItemInfo) -> Self {
        Self {
            kind: value.kind.clone(),
            loc: value.loc.as_ref().map(Into::into),
            message: value.message.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use react_compiler::entrypoint::compile_result::{
        CompileResult, CompilerErrorDetailInfo, LoggerEvent, LoggerPosition, LoggerSourceLocation,
    };

    use super::{Severity, compile_result_to_diagnostics};

    fn loc() -> LoggerSourceLocation {
        LoggerSourceLocation {
            start: LoggerPosition {
                line: 3,
                column: 10,
                index: Some(42),
            },
            end: LoggerPosition {
                line: 3,
                column: 21,
                index: Some(53),
            },
            filename: Some("input.tsx".into()),
            identifier_name: Some("value".into()),
        }
    }

    fn detail(category: &str, severity: &str) -> CompilerErrorDetailInfo {
        CompilerErrorDetailInfo {
            category: category.into(),
            reason: format!("{category} reason"),
            description: Some(format!("{category} description")),
            severity: severity.into(),
            suggestions: None,
            details: None,
            loc: Some(loc()),
        }
    }

    fn diagnostic_for(category: &str, severity: &str) -> super::DiagnosticMessage {
        let result = CompileResult::Success {
            ast: None,
            events: vec![LoggerEvent::CompileErrorWithLoc {
                fn_loc: loc(),
                detail: detail(category, severity),
            }],
            ordered_log: Vec::new(),
            renames: Vec::new(),
            timing: Vec::new(),
        };

        compile_result_to_diagnostics(&result, true)
            .into_iter()
            .next()
            .unwrap()
    }

    #[test]
    fn diagnostic_rule_ids() {
        let diagnostic = diagnostic_for("Config", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("Config"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("config"));

        let diagnostic = diagnostic_for("ErrorBoundaries", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("ErrorBoundaries"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("error-boundaries"));

        let diagnostic = diagnostic_for("Gating", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("Gating"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("gating"));

        let diagnostic = diagnostic_for("Globals", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("Globals"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("globals"));

        let diagnostic = diagnostic_for("Immutability", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("Immutability"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("immutability"));

        let diagnostic = diagnostic_for("IncompatibleLibrary", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("IncompatibleLibrary"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("incompatible-library"));

        let diagnostic = diagnostic_for("PreserveManualMemo", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("PreserveManualMemo"));
        assert_eq!(
            diagnostic.rule_id.as_deref(),
            Some("preserve-manual-memoization")
        );

        let diagnostic = diagnostic_for("Purity", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("Purity"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("purity"));

        let diagnostic = diagnostic_for("Refs", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("Refs"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("refs"));

        let diagnostic = diagnostic_for("EffectSetState", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("EffectSetState"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("set-state-in-effect"));

        let diagnostic = diagnostic_for("RenderSetState", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("RenderSetState"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("set-state-in-render"));

        let diagnostic = diagnostic_for("StaticComponents", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("StaticComponents"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("static-components"));

        let diagnostic = diagnostic_for("UnsupportedSyntax", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("UnsupportedSyntax"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("unsupported-syntax"));

        let diagnostic = diagnostic_for("UseMemo", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("UseMemo"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("use-memo"));

        let diagnostic = diagnostic_for("Hooks", "Error");
        assert_eq!(diagnostic.category.as_deref(), Some("Hooks"));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("hooks"));
        assert_ne!(diagnostic.rule_id.as_deref(), Some("rules-of-hooks"));
    }

    #[test]
    fn preserves_structured_diagnostic_location() {
        let diagnostic = diagnostic_for("Refs", "Error");
        let loc = diagnostic.loc.expect("expected loc");

        assert_eq!(loc.start.line, 3);
        assert_eq!(loc.start.column, 10);
        assert_eq!(loc.start.index, Some(42));
        assert_eq!(loc.end.line, 3);
        assert_eq!(loc.end.column, 21);
        assert_eq!(loc.end.index, Some(53));
        assert_eq!(loc.filename.as_deref(), Some("input.tsx"));
        assert_eq!(loc.identifier_name.as_deref(), Some("value"));
    }

    #[test]
    fn maps_warning_severity_without_suppressing_lint_output() {
        let diagnostic = diagnostic_for("UnsupportedSyntax", "Warning");

        assert!(matches!(diagnostic.severity, Severity::Warning));
        assert_eq!(diagnostic.rule_id.as_deref(), Some("unsupported-syntax"));
    }
}
