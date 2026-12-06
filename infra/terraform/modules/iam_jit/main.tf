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

variable "sso_instance_arn" {
  type    = string
  default = ""
}

variable "siem_logs_bucket_id" {
  type = string
}

variable "logs_kms_key_arn" {
  type = string
}

variable "is_organization_trail" {
  type    = bool
  default = false
}

variable "tombstones_bucket_arn" {
  type    = string
  default = ""
}

variable "app_kek_kms_key_arn" {
  type    = string
  default = ""
}

# Zero standing IAM users: all operator access uses AWS IAM Identity Center JIT permission sets (<= 1h).
resource "aws_ssoadmin_permission_set" "operator_jit" {
  count            = var.sso_instance_arn != "" ? 1 : 0
  name             = "OrcinusOperatorJIT-${var.environment}"
  description      = "Time-bound operator access (max 1 hour) for ${var.environment}"
  instance_arn     = var.sso_instance_arn
  session_duration = "PT1H"
}

resource "aws_ssoadmin_managed_policy_attachment" "operator_readonly" {
  count              = var.sso_instance_arn != "" ? 1 : 0
  instance_arn       = var.sso_instance_arn
  managed_policy_arn = "arn:aws:iam::aws:policy/ReadOnlyAccess"
  permission_set_arn = aws_ssoadmin_permission_set.operator_jit[0].arn
}

resource "aws_cloudwatch_log_group" "cloudtrail" {
  name              = "/orcinus/${var.environment}/cloudtrail"
  retention_in_days = 400
  kms_key_id        = var.logs_kms_key_arn
}

resource "aws_iam_role" "cloudtrail_logs" {
  name = "orcinus-${var.environment}-cloudtrail-cw"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "cloudtrail.amazonaws.com" }
      Action    = "sts:AssumeRole"
    }]
  })
}

resource "aws_iam_role_policy" "cloudtrail_logs" {
  name = "cloudtrail-cw-put"
  role = aws_iam_role.cloudtrail_logs.id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect   = "Allow"
      Action   = ["logs:CreateLogStream", "logs:PutLogEvents"]
      Resource = "${aws_cloudwatch_log_group.cloudtrail.arn}:*"
    }]
  })
}

resource "aws_cloudtrail" "audit" {
  #checkov:skip=CKV_AWS_252:CloudTrail writes to WORM S3 + CloudWatch Logs; SNS alerts wired in S3
  name                          = "orcinus-${var.environment}-trail"
  s3_bucket_name                = var.siem_logs_bucket_id
  include_global_service_events = true
  is_multi_region_trail         = true
  is_organization_trail         = var.is_organization_trail
  enable_log_file_validation    = true
  kms_key_id                    = var.logs_kms_key_arn
  cloud_watch_logs_group_arn    = "${aws_cloudwatch_log_group.cloudtrail.arn}:*"
  cloud_watch_logs_role_arn     = aws_iam_role.cloudtrail_logs.arn
}

output "trail_arn" {
  value = aws_cloudtrail.audit.arn
}

# Put-only IAM policy for runtime erasure path (cannot Get/List/Delete tombstones)
resource "aws_iam_policy" "erasure_tombstone_put_only" {
  count = var.tombstones_bucket_arn != "" ? 1 : 0
  name  = "orcinus-${var.environment}-erasure-tombstone-put"
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = concat(
      [{
        Effect   = "Allow"
        Action   = ["s3:PutObject"]
        Resource = "${var.tombstones_bucket_arn}/*"
      }],
      var.app_kek_kms_key_arn != "" ? [{
        Effect   = "Allow"
        Action   = ["kms:Encrypt", "kms:Decrypt", "kms:GenerateDataKey*", "kms:DescribeKey"]
        Resource = var.app_kek_kms_key_arn
      }] : []
    )
  })
}

# Read-only IAM policy for DR restore drill tombstone replay
resource "aws_iam_policy" "restore_tombstone_readonly" {
  count = var.tombstones_bucket_arn != "" ? 1 : 0
  name  = "orcinus-${var.environment}-restore-tombstone-read"
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect   = "Allow"
      Action   = ["s3:GetObject", "s3:ListBucket"]
      Resource = [var.tombstones_bucket_arn, "${var.tombstones_bucket_arn}/*"]
    }]
  })
}
