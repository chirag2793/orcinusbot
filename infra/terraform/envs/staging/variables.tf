variable "environment" {
  type    = string
  default = "staging"
}

variable "account_id" {
  type    = string
  default = "222222222222"
}

variable "region" {
  type    = string
  default = "eu-central-1"
}

variable "vpc_cidr" {
  type    = string
  default = "10.20.0.0/16"
}

variable "sso_instance_arn" {
  type    = string
  default = ""
}
