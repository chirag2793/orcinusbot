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

variable "region" {
  type    = string
  default = "eu-central-1"
}

variable "vpc_cidr" {
  type = string
}

variable "logs_kms_key_arn" {
  type = string
}

locals {
  azs = ["${var.region}a", "${var.region}b", "${var.region}c"]
}

resource "aws_vpc" "main" {
  cidr_block           = var.vpc_cidr
  enable_dns_support   = true
  enable_dns_hostnames = true

  tags = {
    Name        = "orcinus-${var.environment}-vpc"
    Environment = var.environment
  }
}

# Tiers: edge (public), app (private), data (isolated, no internet), sandbox (isolated egress via proxy)
resource "aws_subnet" "edge" {
  count                   = 3
  vpc_id                  = aws_vpc.main.id
  cidr_block              = cidrsubnet(var.vpc_cidr, 4, count.index)
  availability_zone       = local.azs[count.index]
  map_public_ip_on_launch = false

  tags = {
    Name = "orcinus-${var.environment}-edge-${count.index}"
    Tier = "edge"
  }
}

resource "aws_subnet" "app" {
  count             = 3
  vpc_id            = aws_vpc.main.id
  cidr_block        = cidrsubnet(var.vpc_cidr, 4, count.index + 3)
  availability_zone = local.azs[count.index]

  tags = {
    Name = "orcinus-${var.environment}-app-${count.index}"
    Tier = "app"
  }
}

resource "aws_subnet" "data" {
  count             = 3
  vpc_id            = aws_vpc.main.id
  cidr_block        = cidrsubnet(var.vpc_cidr, 4, count.index + 6)
  availability_zone = local.azs[count.index]

  tags = {
    Name = "orcinus-${var.environment}-data-${count.index}"
    Tier = "data"
  }
}

resource "aws_subnet" "sandbox" {
  count             = 3
  vpc_id            = aws_vpc.main.id
  cidr_block        = cidrsubnet(var.vpc_cidr, 4, count.index + 9)
  availability_zone = local.azs[count.index]

  tags = {
    Name = "orcinus-${var.environment}-sandbox-${count.index}"
    Tier = "sandbox"
  }
}

resource "aws_internet_gateway" "igw" {
  vpc_id = aws_vpc.main.id
  tags   = { Name = "orcinus-${var.environment}-igw" }
}

resource "aws_route_table" "edge" {
  vpc_id = aws_vpc.main.id
  route {
    cidr_block = "0.0.0.0/0"
    gateway_id = aws_internet_gateway.igw.id
  }
  tags = { Name = "orcinus-${var.environment}-edge-rt" }
}

resource "aws_route_table_association" "edge" {
  count          = 3
  subnet_id      = aws_subnet.edge[count.index].id
  route_table_id = aws_route_table.edge.id
}

# Data tier has strictly no route to internet (local VPC + S3 gateway endpoint only)
resource "aws_route_table" "data" {
  vpc_id = aws_vpc.main.id
  tags   = { Name = "orcinus-${var.environment}-data-rt" }
}

resource "aws_route_table_association" "data" {
  count          = 3
  subnet_id      = aws_subnet.data[count.index].id
  route_table_id = aws_route_table.data.id
}

resource "aws_route_table" "app" {
  vpc_id = aws_vpc.main.id
  tags   = { Name = "orcinus-${var.environment}-app-rt" }
}

resource "aws_route_table_association" "app" {
  count          = 3
  subnet_id      = aws_subnet.app[count.index].id
  route_table_id = aws_route_table.app.id
}

resource "aws_route_table" "sandbox" {
  vpc_id = aws_vpc.main.id
  tags   = { Name = "orcinus-${var.environment}-sandbox-rt" }
}

resource "aws_route_table_association" "sandbox" {
  count          = 3
  subnet_id      = aws_subnet.sandbox[count.index].id
  route_table_id = aws_route_table.sandbox.id
}

# Segregated security groups (SG-to-SG rules)
resource "aws_default_security_group" "default" {
  vpc_id = aws_vpc.main.id
}

resource "aws_security_group" "edge" {
  #checkov:skip=CKV2_AWS_5:Attached to edge ALB/NLB resources in S2+ compute stack
  name        = "orcinus-${var.environment}-edge-sg"
  description = "Public edge tier"
  vpc_id      = aws_vpc.main.id

  ingress {
    description = "TLS 1.3 ingress"
    from_port   = 443
    to_port     = 443
    protocol    = "tcp"
    cidr_blocks = ["0.0.0.0/0"]
  }
}

resource "aws_security_group" "app" {
  #checkov:skip=CKV2_AWS_5:Attached to control-plane ECS/EKS compute in S2+ stack
  name        = "orcinus-${var.environment}-app-sg"
  description = "Control plane application tier"
  vpc_id      = aws_vpc.main.id

  ingress {
    description     = "From edge tier"
    from_port       = 8443
    to_port         = 8443
    protocol        = "tcp"
    security_groups = [aws_security_group.edge.id]
  }
}

resource "aws_security_group" "data" {
  #checkov:skip=CKV2_AWS_5:Attached to RDS Postgres instance via vpc_security_group_ids
  name        = "orcinus-${var.environment}-data-sg"
  description = "Data tier (RDS Postgres)"
  vpc_id      = aws_vpc.main.id

  ingress {
    description     = "Postgres TLS from app tier only"
    from_port       = 5432
    to_port         = 5432
    protocol        = "tcp"
    security_groups = [aws_security_group.app.id]
  }
}

resource "aws_security_group" "sandbox" {
  #checkov:skip=CKV2_AWS_5:Attached to sandbox pool runners in S2+ stack
  name        = "orcinus-${var.environment}-sandbox-sg"
  description = "Sandbox pool tier (no direct ingress from internet or data tier)"
  vpc_id      = aws_vpc.main.id
}

resource "aws_security_group" "vpce" {
  name        = "orcinus-${var.environment}-vpce-sg"
  description = "VPC interface endpoints"
  vpc_id      = aws_vpc.main.id

  ingress {
    description     = "HTTPS from app and sandbox"
    from_port       = 443
    to_port         = 443
    protocol        = "tcp"
    security_groups = [aws_security_group.app.id, aws_security_group.sandbox.id]
  }
}

resource "aws_security_group_rule" "edge_to_app" {
  description              = "Allow HTTPS from edge tier to app tier"
  type                     = "egress"
  from_port                = 8443
  to_port                  = 8443
  protocol                 = "tcp"
  security_group_id        = aws_security_group.edge.id
  source_security_group_id = aws_security_group.app.id
}

resource "aws_security_group_rule" "app_to_data" {
  description              = "Allow Postgres TLS from app tier to data tier"
  type                     = "egress"
  from_port                = 5432
  to_port                  = 5432
  protocol                 = "tcp"
  security_group_id        = aws_security_group.app.id
  source_security_group_id = aws_security_group.data.id
}

resource "aws_security_group_rule" "app_to_vpce" {
  description              = "Allow HTTPS from app tier to VPC endpoints"
  type                     = "egress"
  from_port                = 443
  to_port                  = 443
  protocol                 = "tcp"
  security_group_id        = aws_security_group.app.id
  source_security_group_id = aws_security_group.vpce.id
}

# VPC Endpoints: S3 (Gateway) + KMS, STS, CloudWatch Logs (Interface)
resource "aws_vpc_endpoint" "s3" {
  vpc_id            = aws_vpc.main.id
  service_name      = "com.amazonaws.${var.region}.s3"
  vpc_endpoint_type = "Gateway"
  route_table_ids   = [aws_route_table.app.id, aws_route_table.data.id]
}

locals {
  interface_endpoints = toset(["kms", "sts", "logs"])
}

resource "aws_vpc_endpoint" "interface" {
  for_each            = local.interface_endpoints
  vpc_id              = aws_vpc.main.id
  service_name        = "com.amazonaws.${var.region}.${each.key}"
  vpc_endpoint_type   = "Interface"
  private_dns_enabled = true
  subnet_ids          = aws_subnet.app[*].id
  security_group_ids  = [aws_security_group.vpce.id]
}

# VPC Flow Logs
resource "aws_cloudwatch_log_group" "flow_logs" {
  name              = "/orcinus/${var.environment}/vpc-flow-logs"
  retention_in_days = 400
  kms_key_id        = var.logs_kms_key_arn
}

resource "aws_iam_role" "flow_logs" {
  name = "orcinus-${var.environment}-vpc-flow-logs"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "vpc-flow-logs.amazonaws.com" }
      Action    = "sts:AssumeRole"
    }]
  })
}

resource "aws_iam_role_policy" "flow_logs" {
  name = "flow-logs-publish"
  role = aws_iam_role.flow_logs.id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect   = "Allow"
      Action   = ["logs:CreateLogStream", "logs:PutLogEvents", "logs:DescribeLogGroups", "logs:DescribeLogStreams"]
      Resource = "${aws_cloudwatch_log_group.flow_logs.arn}:*"
    }]
  })
}

resource "aws_flow_log" "main" {
  vpc_id               = aws_vpc.main.id
  traffic_type         = "ALL"
  log_destination_type = "cloud-watch-logs"
  log_destination      = aws_cloudwatch_log_group.flow_logs.arn
  iam_role_arn         = aws_iam_role.flow_logs.arn
}

output "vpc_id" {
  value = aws_vpc.main.id
}

output "data_subnet_ids" {
  value = aws_subnet.data[*].id
}

output "app_subnet_ids" {
  value = aws_subnet.app[*].id
}

output "sandbox_subnet_ids" {
  value = aws_subnet.sandbox[*].id
}

output "security_group_ids" {
  value = {
    edge    = aws_security_group.edge.id
    app     = aws_security_group.app.id
    data    = aws_security_group.data.id
    sandbox = aws_security_group.sandbox.id
  }
}
