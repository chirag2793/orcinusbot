output "kms_key_arns" {
  value = module.kms.key_arns
}

output "vpc_id" {
  value = module.vpc.vpc_id
}

output "db_endpoint" {
  value = module.rds.db_endpoint
}

output "siem_logs_bucket_arn" {
  value = module.siem_worm.siem_logs_bucket_arn
}

output "tombstones_bucket_arn" {
  value = module.siem_worm.tombstones_bucket_arn
}
