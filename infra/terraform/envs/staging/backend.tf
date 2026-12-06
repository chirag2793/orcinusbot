terraform {
  required_version = ">= 1.9"
  backend "s3" {
    bucket         = "orcinus-tfstate-staging-222222222222"
    key            = "foundation/terraform.tfstate"
    region         = "eu-central-1"
    dynamodb_table = "orcinus-tflock-staging-222222222222"
    encrypt        = true
  }
}
