variable "environment" {
  type    = string
  default = "dev"
}

variable "account_id" {
  type    = string
  default = "111111111111"
}

variable "region" {
  type    = string
  default = "eu-central-1"
}

variable "vpc_cidr" {
  type    = string
  default = "10.10.0.0/16"
}

variable "sso_instance_arn" {
  type    = string
  default = ""
}
