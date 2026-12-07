# The business spoke: the business site, business.atlas-of-us.com (application/ui/atlas-business-ui), and its API
# (apis/atlas-business-api), the spoke's own logic for putting a person's map to work. One CloudFront serves them: the site from its own
# bucket, /api/business from the business API, and the rest of /api from atlas-api, so it uses the same accounts with no
# CORS. The main site's certificate covers it (*.atlas-of-us.com), and its WAF and SPA rewrite are shared.
# Terraform creates the business API's function from a placeholder and then ignores its code. Real code ships with
# apis/atlas-business-api/deploy.sh.

locals {
  business_api_name    = "atlas-business-api"
  business_name        = "business.${local.website_name}"
  business_bucket_name = "atlas-of-us-business-site"
}

###THE BUSINESS API
resource "aws_lambda_function" "business_api" {
  function_name = local.business_api_name
  role          = aws_iam_role.business_api.arn
  runtime       = "provided.al2023"
  handler       = "bootstrap"
  architectures = ["arm64"]
  filename      = data.archive_file.business_api_placeholder.output_path
  memory_size   = 512
  timeout       = 30

  # X-Ray traces each invocation, and the code sends its spans inside it (observability.tf)
  tracing_config {
    mode = "Active"
  }

  environment {
    variables = merge(
      # the graph, from the same SSM parameters as the api
      { for name, param in data.aws_ssm_parameter.api : name => param.value if startswith(name, "NEO4J_") },
      {
        BUSINESS_URL = "https://${local.business_name}"
        # cognito.tf: checking the tokens people sign in to the business site with
        COGNITO_USER_POOL_ID = aws_cognito_user_pool.accounts.id
        COGNITO_CLIENT_ID    = aws_cognito_user_pool_client.api.id
      },
    )
  }

  # code is deployed outside terraform, don't roll it back to the placeholder
  lifecycle {
    ignore_changes = [filename, source_code_hash]
  }

  depends_on = [aws_cloudwatch_log_group.business_api]
}

data "archive_file" "business_api_placeholder" {
  type        = "zip"
  output_path = "${path.module}/.build/business_api_placeholder.zip"

  source {
    filename = "bootstrap"
    content  = "#!/bin/sh\necho 'placeholder, run apis/atlas-business-api/deploy.sh' >&2\nexit 1\n"
  }
}

resource "aws_cloudwatch_log_group" "business_api" {
  name              = "/aws/lambda/${local.business_api_name}"
  retention_in_days = 14
}

resource "aws_iam_role" "business_api" {
  name = "${local.business_api_name}-lambda"

  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "lambda.amazonaws.com" }
      Action    = "sts:AssumeRole"
    }]
  })
}

resource "aws_iam_role_policy_attachment" "business_api_logs" {
  role       = aws_iam_role.business_api.name
  policy_arn = "arn:aws:iam::aws:policy/service-role/AWSLambdaBasicExecutionRole"
}

# only CloudFront can call it, signed with origin access control
resource "aws_lambda_function_url" "business_api" {
  function_name      = aws_lambda_function.business_api.function_name
  authorization_type = "AWS_IAM"
}

resource "aws_cloudfront_origin_access_control" "business_api" {
  name                              = "${local.business_api_name}-url"
  description                       = "cloudfront signs its requests to the business api function URL"
  origin_access_control_origin_type = "lambda"
  signing_behavior                  = "always"
  signing_protocol                  = "sigv4"
}

resource "aws_lambda_permission" "business_api_url" {
  statement_id           = "AllowCloudFrontFunctionUrl"
  action                 = "lambda:InvokeFunctionUrl"
  function_name          = aws_lambda_function.business_api.function_name
  principal              = "cloudfront.amazonaws.com"
  source_arn             = aws_cloudfront_distribution.business.arn
  function_url_auth_type = "AWS_IAM"
}

resource "aws_lambda_permission" "business_api_invoke" {
  statement_id             = "AllowCloudFrontInvokeViaFunctionUrl"
  action                   = "lambda:InvokeFunction"
  function_name            = aws_lambda_function.business_api.function_name
  principal                = "cloudfront.amazonaws.com"
  source_arn               = aws_cloudfront_distribution.business.arn
  invoked_via_function_url = true
}

###S3 BUCKET
resource "aws_s3_bucket" "business" {
  bucket        = local.business_bucket_name
  force_destroy = true
}

# only CloudFront reads it, through its origin access identity
resource "aws_s3_bucket_public_access_block" "business" {
  bucket = aws_s3_bucket.business.id

  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_cloudfront_origin_access_identity" "business" {
  comment = "OAI for the business site bucket"
}

resource "aws_s3_bucket_policy" "business" {
  bucket = aws_s3_bucket.business.id

  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Sid    = "AllowCloudFrontAccess"
        Effect = "Allow"
        Principal = {
          AWS = aws_cloudfront_origin_access_identity.business.iam_arn
        }
        Action   = "s3:GetObject"
        Resource = "${aws_s3_bucket.business.arn}/*"
      }
    ]
  })
}

###CLOUDFRONT
resource "aws_cloudfront_distribution" "business" {
  depends_on          = [aws_acm_certificate_validation.cert]
  enabled             = true
  is_ipv6_enabled     = true
  comment             = "The business site"
  default_root_object = "index.html"
  http_version        = "http2" # as the main site's, for safari
  aliases             = [local.business_name]
  web_acl_id          = aws_wafv2_web_acl.cdn.arn

  restrictions {
    geo_restriction {
      restriction_type = "none"
      locations        = []
    }
  }

  origin {
    domain_name = aws_s3_bucket.business.bucket_regional_domain_name
    origin_id   = aws_s3_bucket.business.id

    s3_origin_config {
      origin_access_identity = aws_cloudfront_origin_access_identity.business.cloudfront_access_identity_path
    }
  }

  origin {
    domain_name              = split("/", aws_lambda_function_url.business_api.function_url)[2]
    origin_id                = "business-api-lambda-origin"
    origin_access_control_id = aws_cloudfront_origin_access_control.business_api.id

    custom_origin_config {
      http_port              = 80
      https_port             = 443
      origin_protocol_policy = "https-only"
      origin_ssl_protocols   = ["TLSv1.2"]
      origin_read_timeout    = 30
    }
  }

  # atlas-api, signed by the same origin access control as the main site's
  origin {
    domain_name              = split("/", aws_lambda_function_url.api.function_url)[2]
    origin_id                = "api-lambda-origin"
    origin_access_control_id = aws_cloudfront_origin_access_control.api.id

    custom_origin_config {
      http_port              = 80
      https_port             = 443
      origin_protocol_policy = "https-only"
      origin_ssl_protocols   = ["TLSv1.2"]
      origin_read_timeout    = 60
    }
  }

  default_cache_behavior {
    allowed_methods        = ["GET", "HEAD"]
    cached_methods         = ["GET", "HEAD"]
    target_origin_id       = aws_s3_bucket.business.id
    viewer_protocol_policy = "redirect-to-https"
    compress               = true
    cache_policy_id        = data.aws_cloudfront_cache_policy.caching_optimized.id

    function_association {
      event_type   = "viewer-request"
      function_arn = aws_cloudfront_function.spa_rewrite.arn
    }
  }

  # the site's calls to the business API, which send their own token and body hash, as the main site's do
  ordered_cache_behavior {
    path_pattern             = "/api/business*"
    allowed_methods          = ["DELETE", "GET", "HEAD", "OPTIONS", "PATCH", "POST", "PUT"]
    cached_methods           = ["GET", "HEAD"]
    target_origin_id         = "business-api-lambda-origin"
    viewer_protocol_policy   = "redirect-to-https"
    compress                 = true
    cache_policy_id          = data.aws_cloudfront_cache_policy.caching_disabled.id
    origin_request_policy_id = data.aws_cloudfront_origin_request_policy.all_viewer_except_host.id
  }

  # everything else under /api, signing in included, at atlas-api
  ordered_cache_behavior {
    path_pattern             = "/api/*"
    allowed_methods          = ["DELETE", "GET", "HEAD", "OPTIONS", "PATCH", "POST", "PUT"]
    cached_methods           = ["GET", "HEAD"]
    target_origin_id         = "api-lambda-origin"
    viewer_protocol_policy   = "redirect-to-https"
    compress                 = true
    cache_policy_id          = data.aws_cloudfront_cache_policy.caching_disabled.id
    origin_request_policy_id = data.aws_cloudfront_origin_request_policy.all_viewer_except_host.id
  }

  viewer_certificate {
    acm_certificate_arn      = aws_acm_certificate.cert.arn
    ssl_support_method       = "sni-only"
    minimum_protocol_version = "TLSv1.2_2019"
  }
}

# lets this distribution call the API's function URL, as the main site's does (api_lambda.tf)
resource "aws_lambda_permission" "api_url_business" {
  statement_id           = "AllowBusinessCloudFrontFunctionUrl"
  action                 = "lambda:InvokeFunctionUrl"
  function_name          = aws_lambda_function.api.function_name
  principal              = "cloudfront.amazonaws.com"
  source_arn             = aws_cloudfront_distribution.business.arn
  function_url_auth_type = "AWS_IAM"
}

###DNS
resource "aws_route53_record" "business_a" {
  zone_id = aws_route53_zone.main.zone_id
  name    = local.business_name
  type    = "A"

  alias {
    name                   = aws_cloudfront_distribution.business.domain_name
    zone_id                = aws_cloudfront_distribution.business.hosted_zone_id
    evaluate_target_health = false
  }
}

resource "aws_route53_record" "business_aaaa" {
  zone_id = aws_route53_zone.main.zone_id
  name    = local.business_name
  type    = "AAAA"

  alias {
    name                   = aws_cloudfront_distribution.business.domain_name
    zone_id                = aws_cloudfront_distribution.business.hosted_zone_id
    evaluate_target_health = false
  }
}
