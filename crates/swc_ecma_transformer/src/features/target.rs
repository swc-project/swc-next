use std::{collections::BTreeMap, error::Error, fmt, str::FromStr};

use super::{FeatureSet, Version};

/// The target contains an invalid edition, engine, version or browser query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetError(pub(crate) String);

impl fmt::Display for TargetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for TargetError {}

impl FromStr for Version {
    type Err = TargetError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let invalid = || TargetError(format!("Invalid engine version `{input}`"));
        let mut version = [0; 3];
        for (index, part) in input.split('.').enumerate() {
            if !part.bytes().all(|c| c.is_ascii_digit()) {
                return Err(invalid());
            }
            *version.get_mut(index).ok_or_else(invalid)? = part.parse().map_err(|_| invalid())?;
        }
        Ok(Self(version[0], version[1], version[2]))
    }
}

impl FeatureSet {
    /// Features standardized by an edition in the supported range (2015–2026).
    pub fn from_edition(year: u16) -> Result<Self, TargetError> {
        if !(2015..=2026).contains(&year) {
            return Err(TargetError(format!(
                "Unsupported ECMAScript edition `{year}`"
            )));
        }
        Ok(Self::matching(|feature| feature.edition() <= year))
    }

    /// Parse an ES preset or a Browserslist query.
    pub fn from_query(query: &str) -> Result<Self, TargetError> {
        ResolvedTarget::from_query(query).map(|target| target.supported())
    }

    /// Capabilities shared by all listed engines at their minimum versions.
    pub fn from_engines<'a>(
        engines: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self, TargetError> {
        ResolvedTarget::from_engines(engines).map(|target| target.supported())
    }

    /// Resolve queries using bundled browser data.
    pub fn from_browserslist(queries: &[impl AsRef<str>]) -> Result<Self, TargetError> {
        ResolvedTarget::from_browserslist(queries).map(|target| target.supported())
    }
}

/// A syntax preset or the oldest matching releases of each engine. Keeping
/// the releases lets runtime compatibility data share the query resolution.
#[derive(Debug, Clone, Eq, Hash, PartialEq)]
pub struct ResolvedTarget {
    supported: FeatureSet,
    pub(crate) engines: Option<BTreeMap<String, Version>>,
}

impl ResolvedTarget {
    pub fn supported(&self) -> FeatureSet {
        self.supported
    }

    fn preset(supported: FeatureSet) -> Self {
        Self {
            supported,
            engines: None,
        }
    }

    fn releases(engines: BTreeMap<String, Version>) -> Self {
        let supported = FeatureSet::matching(|feature| {
            engines.iter().all(|(name, &version)| {
                feature
                    .minimum(name)
                    .is_some_and(|required| required <= version)
            })
        });
        Self {
            supported,
            engines: Some(engines),
        }
    }

    /// Parse an ES preset (e.g. `es2020` or `esnext`) or a Browserslist query.
    pub fn from_query(query: &str) -> Result<Self, TargetError> {
        if query == "esnext" {
            return Ok(Self::preset(FeatureSet::all()));
        }
        if let Some(year) = query.strip_prefix("es")
            && year.bytes().all(|b| b.is_ascii_digit())
        {
            return FeatureSet::from_edition(
                year.parse()
                    .map_err(|_| TargetError(format!("Invalid ECMAScript edition `{query}`")))?,
            )
            .map(Self::preset);
        }
        Self::from_browserslist(&[query])
    }

    /// Capabilities shared by all listed engines at their minimum versions.
    pub fn from_engines<'a>(
        engines: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self, TargetError> {
        let mut engines = engines.into_iter().peekable();
        if engines.peek().is_none() {
            return Err(TargetError("Expected at least one target engine".into()));
        }
        let mut oldest = BTreeMap::<String, Version>::new();
        for (engine, version) in engines {
            if !matches!(
                engine,
                "chrome"
                    | "edge"
                    | "firefox"
                    | "safari"
                    | "ios"
                    | "opera"
                    | "samsung"
                    | "node"
                    | "deno"
                    | "electron"
                    | "ie"
                    | "android"
                    | "opera_mobile"
                    | "op_mini"
                    | "bb"
                    | "baidu"
                    | "kaios"
                    | "and_qq"
                    | "and_uc"
            ) {
                return Err(TargetError(format!("Unknown target engine `{engine}`")));
            }
            let version = version.parse()?;
            oldest
                .entry(engine.to_owned())
                .and_modify(|v| *v = (*v).min(version))
                .or_insert(version);
        }
        Ok(Self::releases(oldest))
    }

    /// Resolve queries using bundled browser data, without reading configuration files.
    pub fn from_browserslist(queries: &[impl AsRef<str>]) -> Result<Self, TargetError> {
        let defaults = ["defaults"];
        let queries: Vec<_> = if queries.is_empty() {
            defaults.to_vec()
        } else {
            queries.iter().map(AsRef::as_ref).collect()
        };
        let distributions = browserslist::resolve(
            queries,
            &browserslist::Opts {
                mobile_to_desktop: true,
                ..Default::default()
            },
        )
        .map_err(|error| TargetError(error.to_string()))?;

        let mut oldest = BTreeMap::<&str, Version>::new();
        for entry in &distributions {
            let engine = match entry.name() {
                "and_chr" => "chrome",
                "and_ff" => "firefox",
                "ios_saf" => "ios",
                "op_mob" => "opera_mobile",
                "ie_mob" => "ie",
                name => name,
            };
            let version = match entry.version() {
                "TP" => Version(u32::MAX, 0, 0),
                "all" => Version(0, 0, 0),
                range => range
                    .split_once('-')
                    .map_or(range, |(from, _)| from)
                    .parse()?,
            };
            oldest
                .entry(engine)
                .and_modify(|v| *v = (*v).min(version))
                .or_insert(version);
        }
        Ok(Self::releases(
            oldest
                .into_iter()
                .map(|(name, version)| (name.to_owned(), version))
                .collect(),
        ))
    }
}
