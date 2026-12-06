variable "environment" {
  type    = string
  default = "prod"
}

variable "account_id" {
  type    = string
  default = "333333333333"
}

variable "region" {
  type    = string
  default = "eu-central-1"
}

variable "vpc_cidr" {
  type    = string
  default = "10.30.0.0/16"
}

variable "sso_instance_arn" {
  type    = string
  default = ""
}
