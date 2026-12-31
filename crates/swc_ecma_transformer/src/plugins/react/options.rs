#[derive(Debug, Default, Clone, Copy, Eq, Hash, PartialEq)]
pub enum JsxRuntime {
    Classic,
    #[default]
    Automatic,
}

/// JSX configuration targeting Babel 8.
///
/// JSX spread children are supported as an extension in both runtimes.
///
/// `useSpread` and `useBuiltIns` were removed in Babel 8 and are intentionally
/// rejected. Lowering object spread syntax belongs to a separate transform.
#[derive(Debug, Clone, Eq, Hash, PartialEq)]
pub struct JsxOptions {
    /// Keep JSX syntax while running explicitly enabled React transforms.
    pub preserve: bool,
    pub runtime: JsxRuntime,
    pub development: bool,
    /// Opt into development source/self metadata, disabled by default in Babel 8.
    pub source_self: bool,
    pub import_source: Option<String>,
    pub pragma: Option<String>,
    pub pragma_frag: Option<String>,
    pub throw_if_namespace: bool,
    pub pure: Option<bool>,
    pub display_name: bool,
    pub refresh: Option<ReactRefreshOptions>,
}

impl Default for JsxOptions {
    fn default() -> Self {
        Self {
            preserve: false,
            runtime: JsxRuntime::Automatic,
            development: false,
            source_self: false,
            import_source: None,
            pragma: None,
            pragma_frag: None,
            throw_if_namespace: true,
            pure: None,
            display_name: false,
            refresh: None,
        }
    }
}

#[derive(Debug, Clone, Eq, Hash, PartialEq)]
pub struct ReactRefreshOptions {
    pub refresh_reg: String,
    pub refresh_sig: String,
    pub emit_full_signatures: bool,
}

impl Default for ReactRefreshOptions {
    fn default() -> Self {
        Self {
            refresh_reg: "$RefreshReg$".to_owned(),
            refresh_sig: "$RefreshSig$".to_owned(),
            emit_full_signatures: false,
        }
    }
}
