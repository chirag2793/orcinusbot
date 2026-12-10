terraform {
  required_version = ">= 1.9"
  backend "s3" {
    bucket         = "uggla-tfstate-staging-222222222222"
    key            = "foundation/terraform.tfstate"
    region         = "eu-central-1"
    dynamodb_table = "uggla-tflock-staging-222222222222"
    encrypt        = true
  }
}
