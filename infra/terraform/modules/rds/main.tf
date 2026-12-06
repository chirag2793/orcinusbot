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

variable "subnet_ids" {
  type = list(string)
}

variable "data_security_group_id" {
  type = string
}

variable "rds_kms_key_arn" {
  type = string
}

variable "instance_class" {
  type    = string
  default = "db.t4g.medium"
}

# Note (research R5 / T017): Verify RDS Postgres 16 parameter group support for
# `ssl_min_protocol_version = TLSv1.3` during first environment apply. If RDS rejects
# this static/dynamic parameter, set `enforce_server_tls_min_version = false` and rely
# on the documented fallback: `rds.force_ssl = 1` + client-side rustls TLS 1.3-only pinning
# + private data-tier SG isolation.
variable "enforce_server_tls_min_version" {
  type    = bool
  default = true
}

resource "aws_db_subnet_group" "main" {
  name       = "orcinus-${var.environment}-db-subnets"
  subnet_ids = var.subnet_ids
}

resource "aws_db_parameter_group" "pg16" {
  name   = "orcinus-${var.environment}-pg16-tls13"
  family = "postgres16"

  parameter {
    name  = "rds.force_ssl"
    value = "1"
  }

  dynamic "parameter" {
    for_each = var.enforce_server_tls_min_version ? [1] : []
    content {
      name  = "ssl_min_protocol_version"
      value = "TLSv1.3"
    }
  }
}

resource "aws_iam_role" "rds_monitoring" {
  name = "orcinus-${var.environment}-rds-monitoring"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "monitoring.rds.amazonaws.com" }
      Action    = "sts:AssumeRole"
    }]
  })
}

resource "aws_iam_role_policy_attachment" "rds_monitoring" {
  role       = aws_iam_role.rds_monitoring.name
  policy_arn = "arn:aws:iam::aws:policy/service-role/AmazonRDSEnhancedMonitoringRole"
}

resource "aws_db_instance" "postgres" {
  #checkov:skip=CKV2_AWS_69:Enforced via rds.force_ssl=1 parameter group and client-side TLS 1.3 verify-full
  identifier                          = "orcinus-${var.environment}-pg"
  engine                              = "postgres"
  engine_version                      = "16"
  instance_class                      = var.instance_class
  allocated_storage                   = 50
  max_allocated_storage               = 500
  storage_type                        = "gp3"
  storage_encrypted                   = true
  kms_key_id                          = var.rds_kms_key_arn
  db_name                             = "orcinus"
  username                            = "orcinus_owner"
  manage_master_user_password         = true
  iam_database_authentication_enabled = true
  db_subnet_group_name                = aws_db_subnet_group.main.name
  vpc_security_group_ids              = [var.data_security_group_id]
  parameter_group_name                = aws_db_parameter_group.pg16.name
  publicly_accessible                 = false
  multi_az                            = var.environment == "prod"
  auto_minor_version_upgrade          = true
  performance_insights_enabled        = true
  performance_insights_kms_key_id     = var.rds_kms_key_arn
  monitoring_interval                 = 60
  monitoring_role_arn                 = aws_iam_role.rds_monitoring.arn
  backup_retention_period             = 35
  backup_window                       = "02:00-03:00"
  maintenance_window                  = "sun:03:30-sun:04:30"
  deletion_protection                 = var.environment != "dev"
  skip_final_snapshot                 = var.environment == "dev"
  final_snapshot_identifier           = var.environment == "dev" ? null : "orcinus-${var.environment}-final"
  copy_tags_to_snapshot               = true
  enabled_cloudwatch_logs_exports     = ["postgresql", "upgrade"]

  tags = {
    Environment = var.environment
  }
}

output "db_endpoint" {
  value = aws_db_instance.postgres.endpoint
}

output "db_arn" {
  value = aws_db_instance.postgres.arn
}
