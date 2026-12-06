terraform {
  required_version = ">= 1.9"
  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 5.0"
    }
  }
}

variable "environment" {
  type = string
}

variable "account_id" {
  type = string
}

variable "s3_kms_key_arn" {
  type = string
}

variable "siem_retention_days" {
  type    = number
  default = 400
}

variable "app_role_arns" {
  type    = list(string)
  default = []
}

variable "restore_role_arns" {
  type    = list(string)
  default = []
}

locals {
  lock_mode = contains(["staging", "prod"], var.environment) ? "COMPLIANCE" : "GOVERNANCE"
  buckets = {
    siem_logs               = "orcinus-${var.environment}-${var.account_id}-siem-logs"
    shredded_key_tombstones = "orcinus-${var.environment}-${var.account_id}-shredded-key-tombstones"
  }
}

resource "aws_s3_bucket" "worm" {
  #checkov:skip=CKV_AWS_144:Single-region eu-central-1 residency (Constitution VII) forbids cross-region replication
  #checkov:skip=CKV_AWS_18:WORM audit/tombstone buckets are log targets; S3 data events captured by CloudTrail
  #checkov:skip=CKV2_AWS_62:Event notifications wired in S3 SIEM shipper stage
  for_each            = local.buckets
  bucket              = each.value
  object_lock_enabled = true

  tags = {
    Environment = var.environment
    LockMode    = local.lock_mode
  }
}

resource "aws_s3_bucket_versioning" "worm" {
  for_each = local.buckets
  bucket   = aws_s3_bucket.worm[each.key].id
  versioning_configuration {
    status = "Enabled"
  }
}

resource "aws_s3_bucket_server_side_encryption_configuration" "worm" {
  for_each = local.buckets
  bucket   = aws_s3_bucket.worm[each.key].id
  rule {
    apply_server_side_encryption_by_default {
      sse_algorithm     = "aws:kms"
      kms_master_key_id = var.s3_kms_key_arn
    }
    bucket_key_enabled = true
  }
}

resource "aws_s3_bucket_public_access_block" "worm" {
  for_each                = local.buckets
  bucket                  = aws_s3_bucket.worm[each.key].id
  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_s3_bucket_lifecycle_configuration" "worm" {
  for_each = local.buckets
  bucket   = aws_s3_bucket.worm[each.key].id

  rule {
    id     = "abort-incomplete-multipart"
    status = "Enabled"
    filter {}
    abort_incomplete_multipart_upload {
      days_after_initiation = 7
    }
  }
}

resource "aws_s3_bucket_object_lock_configuration" "siem" {
  bucket = aws_s3_bucket.worm["siem_logs"].id
  rule {
    default_retention {
      mode = local.lock_mode
      days = var.siem_retention_days
    }
  }
}

# Tombstone bucket holds no expiry rule by default; objects are retained long-lived under WORM lock.
resource "aws_s3_bucket_object_lock_configuration" "tombstones" {
  bucket = aws_s3_bucket.worm["shredded_key_tombstones"].id
  rule {
    default_retention {
      mode  = local.lock_mode
      years = 10
    }
  }
}

data "aws_iam_policy_document" "worm_policy" {
  for_each = local.buckets

  statement {
    sid     = "DenyInsecureTransport"
    effect  = "Deny"
    actions = ["s3:*"]
    principals {
      type        = "*"
      identifiers = ["*"]
    }
    resources = [
      aws_s3_bucket.worm[each.key].arn,
      "${aws_s3_bucket.worm[each.key].arn}/*",
    ]
    condition {
      test     = "Bool"
      variable = "aws:SecureTransport"
      values   = ["false"]
    }
  }

  statement {
    sid     = "DenyUnencryptedOrNonKmsPuts"
    effect  = "Deny"
    actions = ["s3:PutObject"]
    principals {
      type        = "*"
      identifiers = ["*"]
    }
    resources = ["${aws_s3_bucket.worm[each.key].arn}/*"]
    condition {
      test     = "StringNotEquals"
      variable = "s3:x-amz-server-side-encryption"
      values   = ["aws:kms"]
    }
  }

  statement {
    sid     = "DenyWrongKmsKey"
    effect  = "Deny"
    actions = ["s3:PutObject"]
    principals {
      type        = "*"
      identifiers = ["*"]
    }
    resources = ["${aws_s3_bucket.worm[each.key].arn}/*"]
    condition {
      test     = "StringNotEquals"
      variable = "s3:x-amz-server-side-encryption-aws-kms-key-id"
      values   = [var.s3_kms_key_arn]
    }
  }

  dynamic "statement" {
    for_each = each.key == "siem_logs" ? [1] : []
    content {
      sid    = "AllowCloudTrailAclAndWrite"
      effect = "Allow"
      principals {
        type        = "Service"
        identifiers = ["cloudtrail.amazonaws.com"]
      }
      actions   = ["s3:GetBucketAcl", "s3:PutObject"]
      resources = [aws_s3_bucket.worm[each.key].arn, "${aws_s3_bucket.worm[each.key].arn}/*"]
    }
  }

  dynamic "statement" {
    for_each = each.key == "shredded_key_tombstones" && length(var.app_role_arns) > 0 ? [1] : []
    content {
      sid    = "AllowAppWriteOnlyTombstones"
      effect = "Allow"
      principals {
        type        = "AWS"
        identifiers = var.app_role_arns
      }
      actions   = ["s3:PutObject"]
      resources = ["${aws_s3_bucket.worm[each.key].arn}/*"]
    }
  }

  dynamic "statement" {
    for_each = each.key == "shredded_key_tombstones" && length(var.app_role_arns) > 0 ? [1] : []
    content {
      sid    = "DenyAppReadOrDeleteTombstones"
      effect = "Deny"
      principals {
        type        = "AWS"
        identifiers = var.app_role_arns
      }
      actions = [
        "s3:GetObject",
        "s3:ListBucket",
        "s3:DeleteObject",
        "s3:DeleteObjectVersion",
        "s3:PutObjectRetention",
        "s3:BypassGovernanceRetention",
      ]
      resources = [
        aws_s3_bucket.worm[each.key].arn,
        "${aws_s3_bucket.worm[each.key].arn}/*",
      ]
    }
  }

  dynamic "statement" {
    for_each = each.key == "shredded_key_tombstones" && length(var.restore_role_arns) > 0 ? [1] : []
    content {
      sid    = "AllowRestoreReadTombstones"
      effect = "Allow"
      principals {
        type        = "AWS"
        identifiers = var.restore_role_arns
      }
      actions   = ["s3:GetObject", "s3:ListBucket"]
      resources = [aws_s3_bucket.worm[each.key].arn, "${aws_s3_bucket.worm[each.key].arn}/*"]
    }
  }
}

resource "aws_s3_bucket_policy" "worm" {
  for_each = local.buckets
  bucket   = aws_s3_bucket.worm[each.key].id
  policy   = data.aws_iam_policy_document.worm_policy[each.key].json
}

output "siem_logs_bucket_arn" {
  value = aws_s3_bucket.worm["siem_logs"].arn
}

output "siem_logs_bucket_id" {
  value = aws_s3_bucket.worm["siem_logs"].id
}

output "tombstones_bucket_arn" {
  value = aws_s3_bucket.worm["shredded_key_tombstones"].arn
}
