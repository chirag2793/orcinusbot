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
    role_arn     = "arn:aws:iam::${var.account_id}:role/UgglaTerraformDeploy"
    session_name = "terraform-prod"
  }

  default_tags {
    tags = {
      Project     = "Uggla"
      Environment = "prod"
      ManagedBy   = "Terraform"
    }
  }
}
