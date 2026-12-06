package orcinus.isolation

import rego.v1

# FR-007 / FR-011: EU region lock, zero standing IAM users, JIT session <= 1h.

deny contains msg if {
    rc := input.resource_changes[_]
    rc.type == "aws_iam_user"
    msg := sprintf("standing IAM user %s is forbidden (use Identity Center JIT)", [rc.address])
}

deny contains msg if {
    rc := input.resource_changes[_]
    rc.type == "aws_ssoadmin_permission_set"
    rc.change.after.session_duration != "PT1H"
    msg := sprintf("permission set %s must limit session_duration to PT1H", [rc.address])
}
