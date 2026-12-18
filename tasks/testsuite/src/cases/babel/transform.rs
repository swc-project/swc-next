use std::{
    fs::{self, read_to_string},
    io,
    path::{Path, PathBuf},
};

use jwalk::WalkDir;
use rayon::prelude::*;
use swc_next::js::{JsTransformApiOptions, parser::JsParserConfig};
use swc_next_ecma_ast::{Lang, SourceType};

use super::{INPUT_FILE_NAMES, lang, options::BabelOptions, source_type};
use crate::cases::{Case, TransformCase, fixtures};

const OUTPUT_FILE_NAMES: &[&str] = &[
    "output.js",
    "output.jsx",
    "output.mjs",
    "output.cjs",
    "output.ts",
    "output.tsx",
    "output.mts",
    "output.cts",
];

#[derive(Debug)]
pub struct BabelTransformCase {
    pub path: PathBuf,
    pub name: String,
    pub input: String,
    pub output: String,
    pub options: BabelOptions,
}

struct BabelTransformCasePaths {
    input: PathBuf,
    output: PathBuf,
}

impl BabelTransformCase {
    fn try_read() -> io::Result<Vec<Self>> {
        let packages_dir = fixtures().join("babel/packages");
        let mut case_paths = Vec::new();

        for package in fs::read_dir(&packages_dir)? {
            let package = package?;
            if !package.file_type()?.is_dir() {
                continue;
            }

            let fixture_dir = package.path().join("test/fixtures");
            if !fixture_dir.is_dir() {
                continue;
            }

            for entry in WalkDir::new(&fixture_dir) {
                let Ok(entry) = entry else { continue };
                if !entry.file_type().is_file()
                    || !INPUT_FILE_NAMES.contains(&entry.file_name().to_string_lossy().as_ref())
                {
                    continue;
                }

                let input_path = entry.path();
                let case_dir = input_path.parent().unwrap();
                let Some(output_path) = OUTPUT_FILE_NAMES
                    .iter()
                    .map(|name| case_dir.join(name))
                    .find(|path| path.is_file())
                else {
                    continue;
                };

                case_paths.push(BabelTransformCasePaths {
                    input: input_path,
                    output: output_path,
                });
            }
        }

        let mut cases = case_paths
            .into_par_iter()
            .map(|paths| {
                let case_dir = paths.input.parent().unwrap();
                let options = BabelOptions::from_test_path(case_dir);
                let relative_path = case_dir.strip_prefix(&packages_dir).unwrap();
                let name = relative_path.to_string_lossy().replace('\\', "/");
                let input = read_to_string(&paths.input)?;
                let output = read_to_string(&paths.output)?;
                Ok(Self {
                    path: paths.input,
                    name,
                    input,
                    output,
                    options,
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        cases.sort_unstable_by(|left, right| left.path.cmp(&right.path));
        Ok(cases)
    }
}

impl Case for BabelTransformCase {
    const NAME: &'static str = "babel";

    fn read() -> Vec<Self> {
        Self::try_read().unwrap()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn code(&self) -> &str {
        &self.input
    }

    fn source_type(&self) -> SourceType {
        source_type(&self.path, &self.options)
    }

    fn lang(&self) -> Lang {
        lang(&self.path, &self.options)
    }

    fn expects_error(&self) -> bool {
        false
    }
}

impl TransformCase for BabelTransformCase {
    fn supports_options(&self) -> bool {
        self.options.plugins.errors.is_empty()
            && self.options.plugins.unsupported.is_empty()
            && self.options.presets.errors.is_empty()
            && self.options.presets.unsupported.is_empty()
    }

    fn expected_output(&self) -> Option<&str> {
        Some(&self.output)
    }

    fn options(&self) -> JsTransformApiOptions {
        let mut options: JsTransformApiOptions = self.options.clone().into();
        let babel_root = fixtures().join("babel");
        let relative_path = self.path.strip_prefix(babel_root).unwrap();
        options.filename = Some(format!("<CWD>/{}", relative_path.to_string_lossy()));
        options.parser = Some(JsParserConfig {
            source_type: Some(self.source_type().into()),
            lang: Some(self.lang().into()),
            ..Default::default()
        });
        options
    }
}
