use config::ConfigError;
use serde::de::StdError;
use std::fmt::{Debug, Display, Formatter};
use std::path::{Path, PathBuf};

/// Error returned when loading or deserializing Cocogitto settings.
#[derive(Debug)]
pub struct SettingError {
    path: Option<PathBuf>,
    cause: Box<ConfigError>,
}

impl SettingError {
    pub(crate) fn in_file(path: &Path, cause: ConfigError) -> Self {
        SettingError {
            path: Some(path.to_path_buf()),
            cause: Box::new(cause),
        }
    }
}

impl Display for SettingError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match &self.path {
            Some(path) => writeln!(f, "Invalid config file `{}`", path.display())?,
            None => writeln!(f, "Invalid config")?,
        }

        let cause = self.cause.to_string();
        match unknown_field_suggestion(&cause) {
            Some((field, suggestion)) => {
                writeln!(f, "\tunknown field `{field}`")?;
                writeln!(f, "\tDid you mean `{suggestion}`?")
            }
            None => {
                for line in cause.lines() {
                    writeln!(f, "\t{line}")?;
                }
                Ok(())
            }
        }
    }
}

/// Parse a serde "unknown field `x`, expected one of `a`, `b`" message and find the closest
/// expected field.
fn unknown_field_suggestion(cause: &str) -> Option<(String, String)> {
    let rest = cause.strip_prefix("unknown field `")?;
    let (field, expected) = rest.split_once('`')?;
    let candidates: Vec<String> = expected
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect();
    let suggestion = closest_match(field, &candidates)?;
    Some((field.to_string(), suggestion.to_string()))
}

fn closest_match<'a>(input: &str, candidates: &'a [String]) -> Option<&'a str> {
    let input = input.to_lowercase();
    if input.is_empty() {
        return None;
    }

    if let Some(exact) = candidates.iter().find(|c| c.to_lowercase() == input) {
        return Some(exact);
    }

    let prefix_match = candidates
        .iter()
        .filter(|c| c.len() >= 2 && input.len() >= 2)
        .filter(|c| {
            let c = c.to_lowercase();
            input.starts_with(&c) || c.starts_with(&input)
        })
        .max_by_key(|c| c.len());

    if let Some(candidate) = prefix_match {
        return Some(candidate);
    }

    let max_distance = if input.len() <= 3 { 1 } else { 2 };
    candidates
        .iter()
        .map(|c| (levenshtein(&input, &c.to_lowercase()), c))
        .filter(|(distance, _)| *distance <= max_distance)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, c)| c.as_str())
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut current = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != *cb);
            current[j + 1] = substitution.min(previous[j + 1] + 1).min(current[j] + 1);
        }
        previous = current;
    }
    previous[b.len()]
}

impl From<ConfigError> for SettingError {
    fn from(cause: ConfigError) -> Self {
        SettingError {
            path: None,
            cause: Box::new(cause),
        }
    }
}

impl StdError for SettingError {}

#[cfg(test)]
mod test {
    use super::*;
    use speculoos::prelude::*;

    #[test]
    fn unknown_field_suggestion_finds_closest_field() {
        // Arrange
        let cause = "unknown field `descripton_case`, expected one of `scopes`, `description_case`";

        // Act
        let suggestion = unknown_field_suggestion(cause);

        // Assert
        assert_that!(suggestion).is_equal_to(Some((
            "descripton_case".to_string(),
            "description_case".to_string(),
        )));
    }

    #[test]
    fn unknown_field_suggestion_ignores_unrelated_field() {
        // Arrange
        let cause = "unknown field `zzz`, expected one of `scopes`, `description_case`";

        // Act
        let suggestion = unknown_field_suggestion(cause);

        // Assert
        assert_that!(suggestion).is_none();
    }

    #[test]
    fn unknown_field_suggestion_ignores_other_errors() {
        // Act
        let suggestion =
            unknown_field_suggestion("invalid type: string \"api\", expected a sequence");

        // Assert
        assert_that!(suggestion).is_none();
    }

    #[test]
    fn setting_error_without_path_says_invalid_config() {
        // Arrange
        let error = SettingError::from(ConfigError::Message("boom\nsecond line".to_string()));

        // Act
        let message = error.to_string();

        // Assert
        assert_that!(message).is_equal_to("Invalid config\n\tboom\n\tsecond line\n".to_string());
    }

    #[test]
    fn setting_error_in_file_names_the_file() {
        // Arrange
        let error = SettingError::in_file(
            Path::new(".config/cog.toml"),
            ConfigError::Message("boom".to_string()),
        );

        // Act
        let message = error.to_string();

        // Assert
        assert_that!(message).starts_with("Invalid config file `.config/cog.toml`");
    }
}
