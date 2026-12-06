use orcinus_store::PolicyRuleRecord;

use crate::policy::eval::{PolicyDecision, PolicyInput, evaluate};

/// Evaluates a policy decision in dry-run mode with zero persistence or side effects.
#[must_use]
pub fn dry_run_evaluate(rules: &[PolicyRuleRecord], input: &PolicyInput) -> PolicyDecision {
    evaluate(rules, input)
}
