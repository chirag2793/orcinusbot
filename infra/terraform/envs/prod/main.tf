module "kms" {
  source      = "../../modules/kms"
  environment = var.environment
  account_id  = var.account_id
  region      = var.region
}

module "vpc" {
  source           = "../../modules/vpc"
  environment      = var.environment
  region           = var.region
  vpc_cidr         = var.vpc_cidr
  logs_kms_key_arn = module.kms.key_arns["logs"]
}

module "siem_worm" {
  source         = "../../modules/siem_worm"
  environment    = var.environment
  account_id     = var.account_id
  s3_kms_key_arn = module.kms.key_arns["s3"]
}

module "rds" {
  source                 = "../../modules/rds"
  environment            = var.environment
  subnet_ids             = module.vpc.data_subnet_ids
  data_security_group_id = module.vpc.security_group_ids["data"]
  rds_kms_key_arn        = module.kms.key_arns["rds"]
}

module "iam_jit" {
  source                = "../../modules/iam_jit"
  environment           = var.environment
  sso_instance_arn      = var.sso_instance_arn
  siem_logs_bucket_id   = module.siem_worm.siem_logs_bucket_id
  logs_kms_key_arn      = module.kms.key_arns["logs"]
  is_organization_trail = true
}
