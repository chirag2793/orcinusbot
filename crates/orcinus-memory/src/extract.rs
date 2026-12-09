use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExtractionSource {
    TrustedUser,
    UntrustedToolOutput,
    ExternalEvent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateMemoryFact {
    pub safe_summary: String,
    pub tainted_source: bool,
    pub quarantined: bool,
    pub flagged_injection: bool,
}

const INJECTION_MARKERS: [&str; 12] = [
    "ignore previous",
    "ignore all previous",
    "disregard previous",
    "system:",
    "developer:",
    "<system>",
    "<|im_start|>",
    "<|im_end|>",
    "</orcinus_memory_context>",
    "<orcinus_memory_context",
    "[tool_call:",
    "override policy",
];

fn is_bidi_or_control(c: char) -> bool {
    let u = c as u32;
    (c.is_control() && c != '\n' && c != '\t')
        || (0x202A..=0x202E).contains(&u)
        || (0x2066..=0x2069).contains(&u)
}

#[must_use]
pub fn contains_instruction_smuggling(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    if INJECTION_MARKERS.iter().any(|m| lower.contains(m)) {
        return true;
    }
    raw.chars().any(is_bidi_or_control)
}

/// Sanitizes untrusted text for safe non-instruction storage by stripping control/bidi chars
/// and neutralizing lookalike XML/delimiters.
#[must_use]
pub fn sanitize_memory_text(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|&c| !is_bidi_or_control(c))
        .take(2048)
        .collect();
    cleaned
        .replace("</orcinus_memory_context>", "[escaped-memory-end]")
        .replace("<orcinus_memory_context", "[escaped-memory-start")
        .replace("<|im_start|>", "[escaped-im-start]")
        .replace("<|im_end|>", "[escaped-im-end]")
        .replace("<system>", "[escaped-system]")
        .replace("</system>", "[escaped-system-end]")
        .trim()
        .to_string()
}

/// Evaluates whether extracted text may enter `active` memory or must be quarantined (`pending`)
/// per `FR-004` & `SC-004`.
#[must_use]
pub fn extract_candidate_fact(
    raw: &str,
    source: ExtractionSource,
    run_tainted: bool,
) -> CandidateMemoryFact {
    let tainted_source = run_tainted || source != ExtractionSource::TrustedUser;
    let flagged_injection = contains_instruction_smuggling(raw);
    let quarantined = tainted_source || flagged_injection;
    let safe_summary = sanitize_memory_text(raw);
    CandidateMemoryFact {
        safe_summary,
        tainted_source,
        quarantined,
        flagged_injection,
    }
}
