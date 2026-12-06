package orcinus.tombstone_test

import data.orcinus.tombstone.deny

test_allows_valid_tombstone_config if {
  res := deny with input as {
    "variables": {"environment": {"value": "staging"}},
    "resource_changes": [
      {
        "address": "module.siem_worm.aws_s3_bucket.worm[\"shredded_key_tombstones\"]",
        "type": "aws_s3_bucket",
        "change": {"after": {"bucket": "orcinus-staging-123456789012-shredded-key-tombstones", "object_lock_enabled": true}}
      },
      {
        "address": "module.siem_worm.aws_s3_bucket_object_lock_configuration.tombstones",
        "type": "aws_s3_bucket_object_lock_configuration",
        "name": "tombstones",
        "change": {"after": {"rule": [{"default_retention": [{"mode": "COMPLIANCE"}]}]}}
      }
    ],
    "tombstone_policy_statements": [
      {"role": "app", "effect": "Allow", "actions": ["s3:PutObject"]},
      {"role": "app", "effect": "Deny", "actions": ["s3:GetObject", "s3:DeleteObject"]},
      {"role": "restore", "effect": "Allow", "actions": ["s3:GetObject", "s3:ListBucket"]}
    ]
  }
  count(res) == 0
}

test_denies_app_get_object_on_tombstones if {
  res := deny with input as {
    "variables": {"environment": {"value": "prod"}},
    "resource_changes": [],
    "tombstone_policy_statements": [
      {"role": "app", "effect": "Allow", "actions": ["s3:PutObject", "s3:GetObject"]}
    ]
  }
  count(res) > 0
}
