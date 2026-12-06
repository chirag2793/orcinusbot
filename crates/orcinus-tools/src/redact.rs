use crate::tokenize::detect_pii_spans;

/// Irreversibly redacts detected PII/secret spans for logs, traces, and notifications.
#[must_use]
pub fn redact_pii(text: &str) -> String {
    let spans = detect_pii_spans(text);
    if spans.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut pos = 0usize;
    for m in spans {
        out.push_str(&text[pos..m.start]);
        out.push_str("[REDACTED:");
        out.push_str(m.kind.prefix());
        out.push(']');
        pos = m.end;
    }
    out.push_str(&text[pos..]);
    out
}
