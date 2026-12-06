package orcinus.rds

import rego.v1

# FR-009 / FR-021: RDS must be encrypted at rest, have >= 35d PITR backup retention,
# and enforce rds.force_ssl=1.

deny contains msg if {
    rc := input.resource_changes[_]
    rc.type == "aws_db_instance"
    rc.change.after.storage_encrypted != true
    msg := sprintf("RDS instance %s must have storage_encrypted = true", [rc.address])
}

deny contains msg if {
    rc := input.resource_changes[_]
    rc.type == "aws_db_instance"
    rc.change.after.backup_retention_period < 35
    msg := sprintf("RDS instance %s backup_retention_period must be >= 35 days", [rc.address])
}

deny contains msg if {
    rc := input.resource_changes[_]
    rc.type == "aws_db_parameter_group"
    param := rc.change.after.parameter[_]
    param.name == "rds.force_ssl"
    param.value != "1"
    msg := sprintf("RDS parameter group %s must set rds.force_ssl = 1", [rc.address])
}
