package orcinus.s3_worm

import rego.v1

# FR-010: SIEM logs and shredded-key tombstones buckets must enable Object Lock,
# versioning, KMS encryption, and block all public access.

deny contains msg if {
    rc := input.resource_changes[_]
    rc.type == "aws_s3_bucket"
    rc.change.after.object_lock_enabled != true
    msg := sprintf("S3 bucket %s must enable Object Lock at creation", [rc.address])
}

public_access_blocked(rc) if {
    rc.change.after.block_public_acls == true
    rc.change.after.block_public_policy == true
    rc.change.after.ignore_public_acls == true
    rc.change.after.restrict_public_buckets == true
}

deny contains msg if {
    rc := input.resource_changes[_]
    rc.type == "aws_s3_bucket_public_access_block"
    not public_access_blocked(rc)
    msg := sprintf("S3 public access block %s must block all public access", [rc.address])
}

deny contains msg if {
    rc := input.resource_changes[_]
    rc.type == "aws_kms_key"
    rc.change.after.enable_key_rotation != true
    msg := sprintf("KMS key %s must have automatic rotation enabled", [rc.address])
}
