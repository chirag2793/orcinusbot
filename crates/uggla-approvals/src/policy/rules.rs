use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskClass {
    Read,
    ExternalWrite,
    Send,
    Spend,
    SecretUse,
    Irreversible,
    CredentialChange,
    Unknown,
}

impl RiskClass {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::ExternalWrite => "external_write",
            Self::Send => "send",
            Self::Spend => "spend",
            Self::SecretUse => "secret_use",
            Self::Irreversible => "irreversible",
            Self::CredentialChange => "credential_change",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "read" => Some(Self::Read),
            "external_write" => Some(Self::ExternalWrite),
            "send" => Some(Self::Send),
            "spend" => Some(Self::Spend),
            "secret_use" => Some(Self::SecretUse),
            "irreversible" => Some(Self::Irreversible),
            "credential_change" => Some(Self::CredentialChange),
            "unknown" => Some(Self::Unknown),
            "*" | "any" => None,
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyEffect {
    Allow,
    Ask,
    Deny,
}

impl PolicyEffect {
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "allow" => Some(Self::Allow),
            "ask" => Some(Self::Ask),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaintCondition {
    Any,
    Tainted,
    Untainted,
}

impl TaintCondition {
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "any" => Some(Self::Any),
            "tainted" => Some(Self::Tainted),
            "untainted" => Some(Self::Untainted),
            _ => None,
        }
    }

    #[must_use]
    pub const fn matches(self, tainted: bool) -> bool {
        match self {
            Self::Any => true,
            Self::Tainted => tainted,
            Self::Untainted => !tainted,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleScope {
    Always,
    Run,
}

impl RuleScope {
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "always" => Some(Self::Always),
            "run" => Some(Self::Run),
            _ => None,
        }
    }
}

/// Default risk class table (`FR-005`): unknown tools classify as `Unknown` (fail closed).
#[must_use]
pub fn default_risk_class_for_tool(tool_name: &str) -> RiskClass {
    let lower = tool_name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return RiskClass::Unknown;
    }
    if lower.contains("password") || lower.contains("credential") || lower.contains("rotate_secret")
    {
        return RiskClass::CredentialChange;
    }
    if lower.contains("fill_secret") || lower.contains("secret") || lower == "vault_fill" {
        return RiskClass::SecretUse;
    }
    if lower.contains("delete")
        || lower.contains("destroy")
        || lower.contains("erase")
        || lower.contains("drop")
    {
        return RiskClass::Irreversible;
    }
    if lower.contains("send")
        || lower.contains("email")
        || lower.contains("message")
        || lower.contains("webhook")
    {
        return RiskClass::Send;
    }
    if lower.contains("spend") || lower.contains("pay") || lower.contains("purchase") {
        return RiskClass::Spend;
    }
    if lower.contains("write")
        || lower.contains("post")
        || lower.contains("put")
        || lower.contains("click")
        || lower.contains("type")
        || lower.contains("exec")
        || lower.contains("cdp_act")
    {
        return RiskClass::ExternalWrite;
    }
    if lower.contains("read")
        || lower.contains("get")
        || lower.contains("list")
        || lower.contains("snapshot")
        || lower.contains("open")
        || lower.contains("search")
        || lower.contains("health")
    {
        return RiskClass::Read;
    }
    RiskClass::Unknown
}

/// Default fail-closed policy decision for a risk class when no explicit rule overrides it.
#[must_use]
pub const fn default_effect_for_risk_class(risk: RiskClass) -> PolicyEffect {
    match risk {
        RiskClass::Read => PolicyEffect::Allow,
        RiskClass::ExternalWrite
        | RiskClass::Send
        | RiskClass::Spend
        | RiskClass::SecretUse
        | RiskClass::Irreversible => PolicyEffect::Ask,
        RiskClass::CredentialChange | RiskClass::Unknown => PolicyEffect::Deny,
    }
}

/// Pure-Rust bounded glob matcher supporting `*` and `?` (empty or control-char patterns fail closed).
#[must_use]
pub fn glob_match(pattern: &str, value: &str) -> bool {
    if pattern.is_empty()
        || value.is_empty()
        || pattern.len() > 256
        || value.len() > 512
        || pattern.chars().any(char::is_control)
    {
        return false;
    }
    let p: Vec<char> = pattern.chars().collect();
    let v: Vec<char> = value.chars().collect();
    let (mut pi, mut vi) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_vi = 0usize;

    while vi < v.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == v[vi]) {
            pi += 1;
            vi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_vi = vi;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_vi += 1;
            vi = star_vi;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}
