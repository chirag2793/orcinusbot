terraform {
  required_version = ">= 1.9"
  backend "s3" {
    bucket         = "orcinus-tfstate-prod-333333333333"
    key            = "foundation/terraform.tfstate"
    region         = "eu-central-1"
    dynamodb_table = "orcinus-tflock-prod-333333333333"
    encrypt        = true
  }
}
