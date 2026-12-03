terraform {
  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = ">= 6.28" # aws_lambda_permission.invoked_via_function_url
    }
    archive = {
      source = "hashicorp/archive"
    }
    awscc = {
      source  = "hashicorp/awscc"
      version = ">= 1.111" # awscc_smsvoice_notify_configuration, which the aws provider doesn't have (sms.tf)
    }
  }
}

provider "aws" {
  region                      = local.region
  skip_metadata_api_check     = true
  skip_region_validation      = true
  skip_credentials_validation = true
}

provider "aws" {
  alias  = "us_east_1"
  region = "us-east-1"
}

provider "awscc" {
  region = local.region
}

data "aws_caller_identity" "current" {}
