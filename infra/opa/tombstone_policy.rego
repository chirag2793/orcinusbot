package orcinus.tombstone

deny contains msg if {
  some rc in input.resource_changes
  rc.type == "aws_s3_bucket"
  contains(rc.change.after.bucket, "shredded-key-tombstones")
  not rc.change.after.object_lock_enabled
  msg := sprintf("Tombstone bucket %s must have object_lock_enabled = true", [rc.address])
}

deny contains msg if {
  some rc in input.resource_changes
  rc.type == "aws_s3_bucket_object_lock_configuration"
  rc.name == "tombstones"
  rc.change.after.rule[0].default_retention[0].mode != "COMPLIANCE"
  input.variables.environment.value in {"staging", "prod"}
  msg := sprintf("Tombstone Object Lock mode in %s must be COMPLIANCE", [input.variables.environment.value])
}

deny contains msg if {
  some st in input.tombstone_policy_statements
  st.role == "app"
  some action in st.actions
  action in {"s3:GetObject", "s3:DeleteObject", "s3:BypassGovernanceRetention"}
  st.effect == "Allow"
  msg := sprintf("App role must be put-only on tombstone bucket; forbidden allow action %s", [action])
}
