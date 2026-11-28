use std::{collections::BTreeMap, error::Error, fs, path::Path};

use serde::Deserialize;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Debug, Default)]
pub struct Rules {
    pub(crate) embedded: Embedded,
    pub(crate) max_file_length: Option<usize>,
    pub(crate) max_function_length: Option<usize>,
    pub(crate) max_cyclomatic_complexity: Option<usize>,
    pub(crate) max_nesting_depth: Option<usize>,
    pub(crate) max_parameter_count: Option<usize>,
    pub(crate) count_try_operator: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Embedded {
    pub(crate) max_embedded_test_loc: Option<usize>,
    pub(crate) max_embedded_test_percent: Option<f64>,
}

impl Embedded {
    pub(crate) fn enabled(&self) -> bool {
        self.max_embedded_test_loc.is_some() || self.max_embedded_test_percent.is_some()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LargeFile {
    max_file_length: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LongFunction {
    max_function_length: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ComplexFunction {
    max_cyclomatic_complexity: Option<usize>,
    #[serde(default)]
    count_try_operator: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeepNesting {
    max_nesting_depth: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManyParameters {
    max_parameter_count: Option<usize>,
}

impl Rules {
    fn parse(text: &str) -> Result<Self> {
        // Require a table per rule; serde structs alone can also accept positional arrays.
        let sections: BTreeMap<String, toml::Table> = toml::from_str(text)?;
        let mut rules = Self::default();
        for (name, table) in sections {
            let section = toml::Value::Table(table);
            let context = |error| format!("[{name}]: {error}");
            match name.as_str() {
                "embedded-tests" => {
                    rules.embedded = section.try_into().map_err(context)?;
                    if rules
                        .embedded
                        .max_embedded_test_percent
                        .is_some_and(|p| !(0.0..=100.0).contains(&p))
                    {
                        return Err(
                            "[embedded-tests]: max_embedded_test_percent must be between 0 and 100"
                                .into(),
                        );
                    }
                }
                "large-file" => {
                    rules.max_file_length = section
                        .try_into::<LargeFile>()
                        .map_err(context)?
                        .max_file_length
                }
                "long-function" => {
                    rules.max_function_length = section
                        .try_into::<LongFunction>()
                        .map_err(context)?
                        .max_function_length
                }
                "complex-function" => {
                    let options: ComplexFunction = section.try_into().map_err(context)?;
                    rules.max_cyclomatic_complexity = options.max_cyclomatic_complexity;
                    rules.count_try_operator = options.count_try_operator;
                }
                "deep-nesting" => {
                    rules.max_nesting_depth = section
                        .try_into::<DeepNesting>()
                        .map_err(context)?
                        .max_nesting_depth;
                }
                "many-parameters" => {
                    rules.max_parameter_count = section
                        .try_into::<ManyParameters>()
                        .map_err(context)?
                        .max_parameter_count;
                }
                _ => return Err(format!("unknown rule: {name}").into()),
            }
        }
        Ok(rules)
    }

    pub fn read(path: &Path, optional: bool) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if optional && e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(e) => return Err(format!("{}: {e}", path.display()).into()),
        };
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()).into())
    }

    pub fn load(path: &Path, selected: &[String]) -> Result<Self> {
        Self::read(path, false)?.select(selected)
    }

    fn select(mut self, selected: &[String]) -> Result<Self> {
        for name in selected {
            if !matches!(
                name.as_str(),
                "embedded-tests"
                    | "large-file"
                    | "long-function"
                    | "complex-function"
                    | "deep-nesting"
                    | "many-parameters"
            ) {
                return Err(format!("unknown rule: {name}").into());
            }
        }
        let wanted = |name| selected.is_empty() || selected.iter().any(|s| s == name);
        if !wanted("embedded-tests") {
            self.embedded = Embedded::default();
        }
        if !wanted("large-file") {
            self.max_file_length = None;
        }
        if !wanted("long-function") {
            self.max_function_length = None;
        }
        if !wanted("complex-function") {
            self.max_cyclomatic_complexity = None;
        }
        if !wanted("deep-nesting") {
            self.max_nesting_depth = None;
        }
        if !wanted("many-parameters") {
            self.max_parameter_count = None;
        }
        if !self.embedded.enabled()
            && self.max_file_length.is_none()
            && self.max_function_length.is_none()
            && self.max_cyclomatic_complexity.is_none()
            && self.max_nesting_depth.is_none()
            && self.max_parameter_count.is_none()
        {
            return Err("no thresholds configured for the selected rules".into());
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests;
