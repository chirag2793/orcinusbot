use std::collections::BTreeSet;
use std::sync::LazyLock;

use orcinus_tools::tokenize::{PiiKind, detect_pii_spans};
use regex::Regex;
use thiserror::Error;

use crate::classes::SensitiveClass;

static RE_SSN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{3}-\d{2}-\d{4}\b").expect("valid ssn regex"));

static RE_POSIX_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"/(?:home|Users|var|etc|opt)/[A-Za-z0-9._/\-]+").expect("valid posix path regex")
});

static RE_WIN_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"[A-Za-z]:\\(?:Users|ProgramData|Windows|Temp)\\[A-Za-z0-9._\\\-]+"#)
        .expect("valid win path regex")
});

#[derive(Debug, Error)]
pub enum RedactError {
    #[error("unredacted sensitive class {0:?} detected in hosted payload")]
    ResidualSensitiveData(SensitiveClass),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RedactionSpan {
    class: SensitiveClass,
    start: usize,
    end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactionOutput {
    pub redacted_text: String,
    pub redaction_count: usize,
    pub classes_redacted: BTreeSet<SensitiveClass>,
}

pub struct PrivacyRedactor {
    enabled_classes: BTreeSet<SensitiveClass>,
    known_names: Vec<String>,
}

impl PrivacyRedactor {
    #[must_use]
    pub fn new(enabled_classes: BTreeSet<SensitiveClass>, known_names: Vec<String>) -> Self {
        Self {
            enabled_classes,
            known_names,
        }
    }

    fn collect_spans(&self, input: &str) -> Vec<RedactionSpan> {
        let mut spans = Vec::new();

        for m in detect_pii_spans(input) {
            let class = match m.kind {
                PiiKind::ApiKey => SensitiveClass::Secrets,
                PiiKind::Email => SensitiveClass::Emails,
                PiiKind::Phone => SensitiveClass::Phones,
                PiiKind::Iban | PiiKind::CreditCard => SensitiveClass::Ids,
            };
            if self.enabled_classes.contains(&class) {
                spans.push(RedactionSpan {
                    class,
                    start: m.start,
                    end: m.end,
                });
            }
        }

        if self.enabled_classes.contains(&SensitiveClass::Ids) {
            for m in RE_SSN.find_iter(input) {
                spans.push(RedactionSpan {
                    class: SensitiveClass::Ids,
                    start: m.start(),
                    end: m.end(),
                });
            }
        }

        if self.enabled_classes.contains(&SensitiveClass::Paths) {
            for re in [&*RE_POSIX_PATH, &*RE_WIN_PATH] {
                for m in re.find_iter(input) {
                    spans.push(RedactionSpan {
                        class: SensitiveClass::Paths,
                        start: m.start(),
                        end: m.end(),
                    });
                }
            }
        }

        if self.enabled_classes.contains(&SensitiveClass::Names) {
            for name in &self.known_names {
                if name.is_empty() {
                    continue;
                }
                let mut offset = 0usize;
                while let Some(rel) = input[offset..].find(name.as_str()) {
                    let start = offset + rel;
                    let end = start + name.len();
                    spans.push(RedactionSpan {
                        class: SensitiveClass::Names,
                        start,
                        end,
                    });
                    offset = end;
                }
            }
        }

        spans.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| b.end.cmp(&a.end)));
        let mut merged: Vec<RedactionSpan> = Vec::with_capacity(spans.len());
        for sp in spans {
            if let Some(last) = merged.last()
                && sp.start < last.end
            {
                continue;
            }
            merged.push(sp);
        }
        merged
    }

    #[must_use]
    pub fn redact_for_hosted_llm(&self, input: &str) -> RedactionOutput {
        let spans = self.collect_spans(input);
        let mut out = String::with_capacity(input.len());
        let mut cursor = 0usize;
        let mut classes_redacted = BTreeSet::new();

        for sp in &spans {
            out.push_str(&input[cursor..sp.start]);
            out.push_str(sp.class.placeholder());
            cursor = sp.end;
            classes_redacted.insert(sp.class);
        }
        out.push_str(&input[cursor..]);

        RedactionOutput {
            redacted_text: out,
            redaction_count: spans.len(),
            classes_redacted,
        }
    }

    pub fn assert_clean_for_hosted(&self, payload: &str) -> Result<(), RedactError> {
        if let Some(first) = self.collect_spans(payload).into_iter().next() {
            return Err(RedactError::ResidualSensitiveData(first.class));
        }
        Ok(())
    }
}
