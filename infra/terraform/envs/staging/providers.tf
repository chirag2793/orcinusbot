terraform {
  required_version = ">= 1.9"
  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 5.0"
    }
  }
}

provider "aws" {
  region = var.region

  assume_role {
    role_arn     = "arn:aws:iam::${var.account_id}:role/OrcinusTerraformDeploy"
    session_name = "terraform-staging"
  }

  default_tags {
    tags = {
      Project     = "OrcinusBot"
      Environment = "staging"
      ManagedBy   = "Terraform"
    }
  }
}
