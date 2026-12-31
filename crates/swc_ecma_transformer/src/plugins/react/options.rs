/// How JSX elements and fragments become runtime values.
#[derive(Debug, Default, Clone, Copy, Eq, Hash, PartialEq)]
pub enum JsxRuntime {
    /// Call the configured factory, which must already be in scope.
    Classic,
    /// Request the runtime bindings used by this file.
    #[default]
    Automatic,
}

/// JSX and React transforms. Leading JSX pragmas override the corresponding
/// options when the parser retains comments. Both runtimes accept spread
/// children such as `<List>{...items}</List>`. Object spread in the generated
/// props follows [`Feature::ObjectRestSpread`](crate::Feature::ObjectRestSpread).
#[derive(Debug, Clone, Eq, Hash, PartialEq)]
pub struct JsxOptions {
    /// Keep JSX syntax while running explicitly enabled React transforms.
    pub preserve: bool,
    /// Defaults to [`JsxRuntime::Automatic`].
    pub runtime: JsxRuntime,
    /// Use development calls such as `jsxDEV` in the automatic runtime.
    pub development: bool,
    /// Include source locations and receiver metadata in development mode.
    pub source_self: bool,
    /// Package supplying the automatic runtime. Defaults to `react`.
    pub import_source: Option<String>,
    /// Classic element factory, defaulting to `React.createElement`.
    pub pragma: Option<String>,
    /// Classic fragment expression, defaulting to `React.Fragment`.
    pub pragma_frag: Option<String>,
    /// Report namespaced JSX tags such as `<svg:path />` during lowering.
    pub throw_if_namespace: bool,
    /// Control pure annotations on JSX and recognized React calls. By default
    /// generated calls to a custom factory or import source are unannotated.
    pub pure: Option<bool>,
    /// Infer missing display names for React class factories.
    pub display_name: bool,
    /// Register components and record hook signatures for React Refresh.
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

/// Runtime hooks supplied by the application for React Refresh.
#[derive(Debug, Clone, Eq, Hash, PartialEq)]
pub struct ReactRefreshOptions {
    /// Qualified name of the component registration callback.
    pub refresh_reg: String,
    /// Qualified name of the hook signature factory.
    pub refresh_sig: String,
    /// Keep readable signatures in the output instead of their digests.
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
