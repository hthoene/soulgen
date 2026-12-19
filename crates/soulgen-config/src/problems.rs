//! Collecting the problems of a configuration: every problem is reported at once, each with the
//! path of the option it concerns (`rivers.depth.max: 40 is above 24`).

use std::fmt;

/// Why a configuration was refused: every problem found, each with its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub Vec<String>);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("; "))
    }
}

impl std::error::Error for ConfigError {}

/// The problems found so far while checking a configuration.
#[derive(Debug, Default)]
pub struct Problems {
    list: Vec<String>,
}

impl Problems {
    /// No problems yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a problem of the option at `path`.
    pub fn push(&mut self, path: &str, message: impl fmt::Display) {
        if path.is_empty() {
            self.list.push(message.to_string());
        } else {
            self.list.push(format!("{path}: {message}"));
        }
    }

    /// Records a problem if `value` lies outside `min..=max` (or is not a number).
    pub fn range<T: PartialOrd + fmt::Display>(&mut self, path: &str, value: &T, min: &T, max: &T) {
        if value < min {
            self.push(path, format_args!("{value} is below {min}"));
        } else if value > max {
            self.push(path, format_args!("{value} is above {max}"));
        } else if !(min <= value && value <= max) {
            self.push(path, format_args!("{value} is not a number"));
        }
    }

    /// The number of problems found so far.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether no problem was found.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// `Ok` without problems, otherwise all of them.
    pub fn into_result(self) -> Result<(), ConfigError> {
        if self.list.is_empty() {
            Ok(())
        } else {
            Err(ConfigError(self.list))
        }
    }
}

/// The path of `name` inside the table at `at` (`rivers` + `depth` = `rivers.depth`).
pub fn join(at: &str, name: &str) -> String {
    if at.is_empty() {
        name.to_owned()
    } else {
        format!("{at}.{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_report_the_path_and_the_bound() {
        let mut problems = Problems::new();
        problems.range("rivers.depth", &40, &1, &24);
        problems.range("rivers.width", &0.5, &1.0, &2.0);
        problems.range("rivers.share", &f64::NAN, &0.0, &1.0);
        problems.range("rivers.fine", &3, &1, &24);
        assert_eq!(
            problems.into_result().unwrap_err().0,
            [
                "rivers.depth: 40 is above 24",
                "rivers.width: 0.5 is below 1",
                "rivers.share: NaN is not a number",
            ]
        );
    }
}
