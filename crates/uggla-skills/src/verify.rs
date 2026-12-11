//! Checks a skill (or a goal) declares so a run can verify its own work (spec 018, loops).
//!
//! A check only reads what the run already produced: its final answer and the output of tools
//! it ran under policy. Checks never run tools themselves, so declaring one grants nothing; a
//! check that needs fresh evidence tells the bot which tool to run, and the bot runs it like any
//! other governed step.

use serde::{Deserialize, Serialize};

use crate::error::SkillError;

/// Most checks one skill or one goal may declare.
pub const MAX_CHECKS: usize = 20;
/// Longest pattern or text a check may hold.
pub const MAX_CHECK_TEXT: usize = 500;

/// Which way a metric has to move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// The value must be at least the target; higher is better.
    AtLeast,
    /// The value must be at most the target; lower is better.
    AtMost,
}

/// Where a metric's number is read from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum MetricSource {
    /// The final answer.
    Answer,
    /// The latest output of the named tool.
    Tool { tool: String },
}

/// One deterministic check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Check {
    /// The answer contains `text` (case-insensitive).
    AnswerContains { text: String },
    /// The answer does not contain `text` (case-insensitive).
    AnswerNotContains { text: String },
    /// The answer matches the regular expression.
    AnswerMatches { pattern: String },
    /// The answer is at most this many characters.
    AnswerMaxChars { max: usize },
    /// The answer is a JSON object with these keys (a fenced ```json block counts).
    AnswerJson {
        #[serde(default)]
        required_keys: Vec<String>,
    },
    /// The run called this tool and it returned.
    ToolCalled { tool: String },
    /// The latest output of this tool matches the regular expression.
    ToolOutputMatches { tool: String, pattern: String },
    /// A number read with `pattern` (its first capture group) reaches `target`. Runs with a
    /// metric keep their best attempt and try again until the target is met (hill climbing).
    Metric {
        source: MetricSource,
        pattern: String,
        target: f64,
        direction: Direction,
    },
}

/// A check with an optional note shown to the bot when it fails.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckSpec {
    #[serde(flatten)]
    pub check: Check,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

// `f64` has no `Eq`; checks are compared only as declared values.
impl Eq for CheckSpec {}

fn bounded(label: &str, text: &str) -> Result<(), SkillError> {
    if text.trim().is_empty() || text.len() > MAX_CHECK_TEXT {
        return Err(SkillError::InvalidBundle(format!(
            "check {label} must be 1 to {MAX_CHECK_TEXT} characters"
        )));
    }
    Ok(())
}

fn pattern(text: &str) -> Result<(), SkillError> {
    bounded("pattern", text)?;
    regex::RegexBuilder::new(text)
        .size_limit(1 << 20)
        .build()
        .map(|_| ())
        .map_err(|e| SkillError::InvalidBundle(format!("check pattern does not compile: {e}")))
}

impl CheckSpec {
    /// Rejects empty or oversized text, patterns that do not compile and metrics without a
    /// capture group or with a target that is not a finite number.
    pub fn validate(&self) -> Result<(), SkillError> {
        if let Some(note) = &self.note {
            bounded("note", note)?;
        }
        match &self.check {
            Check::AnswerContains { text } | Check::AnswerNotContains { text } => {
                bounded("text", text)
            }
            Check::AnswerMatches { pattern: p } => pattern(p),
            Check::AnswerMaxChars { max } => {
                if *max == 0 {
                    return Err(SkillError::InvalidBundle(
                        "answer_max_chars needs a positive max".into(),
                    ));
                }
                Ok(())
            }
            Check::AnswerJson { required_keys } => {
                for k in required_keys {
                    bounded("key", k)?;
                }
                Ok(())
            }
            Check::ToolCalled { tool } => bounded("tool", tool),
            Check::ToolOutputMatches { tool, pattern: p } => {
                bounded("tool", tool)?;
                pattern(p)
            }
            Check::Metric {
                source,
                pattern: p,
                target,
                ..
            } => {
                if let MetricSource::Tool { tool } = source {
                    bounded("tool", tool)?;
                }
                pattern(p)?;
                let groups = regex::Regex::new(p)
                    .map(|r| r.captures_len())
                    .unwrap_or_default();
                if groups < 2 {
                    return Err(SkillError::InvalidBundle(
                        "a metric pattern needs one capture group around the number".into(),
                    ));
                }
                if !target.is_finite() {
                    return Err(SkillError::InvalidBundle(
                        "a metric target must be a number".into(),
                    ));
                }
                Ok(())
            }
        }
    }
}

/// Validates a whole list of checks.
pub fn validate_checks(checks: &[CheckSpec]) -> Result<(), SkillError> {
    if checks.len() > MAX_CHECKS {
        return Err(SkillError::InvalidBundle(format!(
            "at most {MAX_CHECKS} checks"
        )));
    }
    checks.iter().try_for_each(CheckSpec::validate)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(check: Check) -> CheckSpec {
        CheckSpec { check, note: None }
    }

    #[test]
    fn checks_parse_from_the_documented_shape() {
        let raw = r#"[
            {"kind": "answer_contains", "text": "done"},
            {"kind": "tool_output_matches", "tool": "run_tests", "pattern": "0 failed",
             "note": "Run the tests and show the summary."},
            {"kind": "metric", "source": {"from": "tool", "tool": "lighthouse"},
             "pattern": "score: (\\d+)", "target": 90, "direction": "at_least"}
        ]"#;
        let checks: Vec<CheckSpec> = serde_json::from_str(raw).unwrap();
        assert_eq!(checks.len(), 3);
        assert!(validate_checks(&checks).is_ok());
        assert_eq!(
            checks[1].note.as_deref(),
            Some("Run the tests and show the summary.")
        );
    }

    #[test]
    fn bundles_without_checks_serialise_as_before() {
        use crate::bundle::{SkillBundle, SkillManifest};
        let bundle = SkillBundle::new(
            SkillManifest {
                name: "n".into(),
                version_label: "1".into(),
                description: String::new(),
                declared_permissions: serde_json::json!({}),
                checks: Vec::new(),
            },
            "do it",
        );
        let json = serde_json::to_value(&bundle).unwrap();
        assert!(json["manifest"].get("checks").is_none());
    }

    #[test]
    fn bad_checks_are_rejected() {
        let no_group = spec(Check::Metric {
            source: MetricSource::Answer,
            pattern: r"\d+".into(),
            target: 1.0,
            direction: Direction::AtLeast,
        });
        assert!(no_group.validate().is_err());
        assert!(
            spec(Check::AnswerMatches {
                pattern: "(".into()
            })
            .validate()
            .is_err()
        );
        assert!(
            spec(Check::AnswerContains { text: " ".into() })
                .validate()
                .is_err()
        );
        assert!(spec(Check::AnswerMaxChars { max: 0 }).validate().is_err());
        let nan = spec(Check::Metric {
            source: MetricSource::Answer,
            pattern: r"(\d+)".into(),
            target: f64::NAN,
            direction: Direction::AtMost,
        });
        assert!(nan.validate().is_err());
        let many = vec![spec(Check::AnswerMaxChars { max: 1 }); MAX_CHECKS + 1];
        assert!(validate_checks(&many).is_err());
    }
}
