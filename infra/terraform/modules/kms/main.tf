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

variable "region" {
  type    = string
  default = "eu-central-1"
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
  key_names = toset(["rds", "s3", "logs", "app-kek"])
}

data "aws_iam_policy_document" "cmk_policy" {
  #checkov:skip=CKV_AWS_109:KMS key policies apply to the key itself and require resource = "*"
  #checkov:skip=CKV_AWS_111:KMS key policies apply to the key itself and require resource = "*"
  #checkov:skip=CKV_AWS_356:KMS key policies apply to the key itself and require resource = "*"
  for_each = local.key_names

  statement {
    sid    = "EnableRootAdmin"
    effect = "Allow"
    principals {
      type        = "AWS"
      identifiers = ["arn:aws:iam::${var.account_id}:root"]
    }
    actions   = ["kms:*"]
    resources = ["*"]
  }

  dynamic "statement" {
    for_each = each.key == "logs" ? [1] : []
    content {
      sid    = "AllowCloudWatchLogsAndCloudTrail"
      effect = "Allow"
      principals {
        type = "Service"
        identifiers = [
          "logs.${var.region}.amazonaws.com",
          "cloudtrail.amazonaws.com",
        ]
      }
      actions = [
        "kms:Encrypt*",
        "kms:Decrypt*",
        "kms:ReEncrypt*",
        "kms:GenerateDataKey*",
        "kms:DescribeKey",
      ]
      resources = ["*"]
    }
  }

  dynamic "statement" {
    for_each = each.key == "s3" ? [1] : []
    content {
      sid    = "AllowS3AndCloudTrail"
      effect = "Allow"
      principals {
        type = "Service"
        identifiers = [
          "s3.amazonaws.com",
          "cloudtrail.amazonaws.com",
        ]
      }
      actions = [
        "kms:Encrypt",
        "kms:Decrypt",
        "kms:ReEncrypt*",
        "kms:GenerateDataKey*",
        "kms:DescribeKey",
      ]
      resources = ["*"]
    }
  }

  dynamic "statement" {
    for_each = length(var.app_role_arns) > 0 && contains(["s3", "app-kek"], each.key) ? [1] : []
    content {
      sid    = "AllowAppRoleCrypto"
      effect = "Allow"
      principals {
        type        = "AWS"
        identifiers = var.app_role_arns
      }
      actions = [
        "kms:Encrypt",
        "kms:Decrypt",
        "kms:GenerateDataKey*",
        "kms:DescribeKey",
      ]
      resources = ["*"]
    }
  }

  dynamic "statement" {
    for_each = length(var.restore_role_arns) > 0 && contains(["s3", "rds"], each.key) ? [1] : []
    content {
      sid    = "AllowRestoreRoleDecrypt"
      effect = "Allow"
      principals {
        type        = "AWS"
        identifiers = var.restore_role_arns
      }
      actions = [
        "kms:Decrypt",
        "kms:DescribeKey",
      ]
      resources = ["*"]
    }
  }
}

resource "aws_kms_key" "cmk" {
  for_each                = local.key_names
  description             = "OrcinusBot ${var.environment} ${each.key} CMK"
  deletion_window_in_days = var.environment == "prod" ? 30 : 7
  enable_key_rotation     = true
  policy                  = data.aws_iam_policy_document.cmk_policy[each.key].json

  tags = {
    Environment = var.environment
    KeyPurpose  = each.key
  }
}

resource "aws_kms_alias" "cmk" {
  for_each      = local.key_names
  name          = "alias/orcinus-${var.environment}-${each.key}"
  target_key_id = aws_kms_key.cmk[each.key].key_id
}

output "key_arns" {
  value = { for k, v in aws_kms_key.cmk : k => v.arn }
}

output "key_ids" {
  value = { for k, v in aws_kms_key.cmk : k => v.key_id }
}
