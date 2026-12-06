terraform {
  required_version = ">= 1.9"
  backend "s3" {
    bucket         = "orcinus-tfstate-dev-111111111111"
    key            = "foundation/terraform.tfstate"
    region         = "eu-central-1"
    dynamodb_table = "orcinus-tflock-dev-111111111111"
    encrypt        = true
  }
}
