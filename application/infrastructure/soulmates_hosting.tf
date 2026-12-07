# The soulmates spoke: the soulmates site, soulmates.atlas-of-us.com (application/ui/atlas-soulmates-ui), and its API
# (apis/atlas-soulmates-api), the spoke's own logic for matching each person with the one person who fits them. One CloudFront serves them: the site from its own
# bucket, /api/soulmates from the soulmates API, and the rest of /api from atlas-api, so it uses the same accounts with no
# CORS. The main site's certificate covers it (*.atlas-of-us.com), and its WAF and SPA rewrite are shared.
# Terraform creates the soulmates API's function from a placeholder and then ignores its code. Real code ships with
# apis/atlas-soulmates-api/deploy.sh.

locals {
  soulmates_api_name    = "atlas-soulmates-api"
  soulmates_name        = "soulmates.${local.website_name}"
  soulmates_bucket_name = "atlas-of-us-soulmates-site"
}

###THE SOULMATES API
resource "aws_lambda_function" "soulmates_api" {
  function_name = local.soulmates_api_name
  role          = aws_iam_role.soulmates_api.arn
  runtime       = "provided.al2023"
  handler       = "bootstrap"
  architectures = ["arm64"]
  filename      = data.archive_file.soulmates_api_placeholder.output_path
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
        SOULMATES_URL = "https://${local.soulmates_name}"
        # cognito.tf: checking the tokens people sign in to the soulmates site with
        COGNITO_USER_POOL_ID = aws_cognito_user_pool.accounts.id
        COGNITO_CLIENT_ID    = aws_cognito_user_pool_client.api.id
      },
    )
  }

  # code is deployed outside terraform, don't roll it back to the placeholder
  lifecycle {
    ignore_changes = [filename, source_code_hash]
  }

  depends_on = [aws_cloudwatch_log_group.soulmates_api]
}

data "archive_file" "soulmates_api_placeholder" {
  type        = "zip"
  output_path = "${path.module}/.build/soulmates_api_placeholder.zip"

  source {
    filename = "bootstrap"
    content  = "#!/bin/sh\necho 'placeholder, run apis/atlas-soulmates-api/deploy.sh' >&2\nexit 1\n"
  }
}

resource "aws_cloudwatch_log_group" "soulmates_api" {
  name              = "/aws/lambda/${local.soulmates_api_name}"
  retention_in_days = 14
}

resource "aws_iam_role" "soulmates_api" {
  name = "${local.soulmates_api_name}-lambda"

  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "lambda.amazonaws.com" }
      Action    = "sts:AssumeRole"
    }]
  })
}

resource "aws_iam_role_policy_attachment" "soulmates_api_logs" {
  role       = aws_iam_role.soulmates_api.name
  policy_arn = "arn:aws:iam::aws:policy/service-role/AWSLambdaBasicExecutionRole"
}

# only CloudFront can call it, signed with origin access control
resource "aws_lambda_function_url" "soulmates_api" {
  function_name      = aws_lambda_function.soulmates_api.function_name
  authorization_type = "AWS_IAM"
}

resource "aws_cloudfront_origin_access_control" "soulmates_api" {
  name                              = "${local.soulmates_api_name}-url"
  description                       = "cloudfront signs its requests to the soulmates api function URL"
  origin_access_control_origin_type = "lambda"
  signing_behavior                  = "always"
  signing_protocol                  = "sigv4"
}

resource "aws_lambda_permission" "soulmates_api_url" {
  statement_id           = "AllowCloudFrontFunctionUrl"
  action                 = "lambda:InvokeFunctionUrl"
  function_name          = aws_lambda_function.soulmates_api.function_name
  principal              = "cloudfront.amazonaws.com"
  source_arn             = aws_cloudfront_distribution.soulmates.arn
  function_url_auth_type = "AWS_IAM"
}

resource "aws_lambda_permission" "soulmates_api_invoke" {
  statement_id             = "AllowCloudFrontInvokeViaFunctionUrl"
  action                   = "lambda:InvokeFunction"
  function_name            = aws_lambda_function.soulmates_api.function_name
  principal                = "cloudfront.amazonaws.com"
  source_arn               = aws_cloudfront_distribution.soulmates.arn
  invoked_via_function_url = true
}

###S3 BUCKET
resource "aws_s3_bucket" "soulmates" {
  bucket        = local.soulmates_bucket_name
  force_destroy = true
}

# only CloudFront reads it, through its origin access identity
resource "aws_s3_bucket_public_access_block" "soulmates" {
  bucket = aws_s3_bucket.soulmates.id

  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_cloudfront_origin_access_identity" "soulmates" {
  comment = "OAI for the soulmates site bucket"
}

resource "aws_s3_bucket_policy" "soulmates" {
  bucket = aws_s3_bucket.soulmates.id

  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Sid    = "AllowCloudFrontAccess"
        Effect = "Allow"
        Principal = {
          AWS = aws_cloudfront_origin_access_identity.soulmates.iam_arn
        }
        Action   = "s3:GetObject"
        Resource = "${aws_s3_bucket.soulmates.arn}/*"
      }
    ]
  })
}

###CLOUDFRONT
resource "aws_cloudfront_distribution" "soulmates" {
  depends_on          = [aws_acm_certificate_validation.cert]
  enabled             = true
  is_ipv6_enabled     = true
  comment             = "The soulmates site"
  default_root_object = "index.html"
  http_version        = "http2" # as the main site's, for safari
  aliases             = [local.soulmates_name]
  web_acl_id          = aws_wafv2_web_acl.cdn.arn

  restrictions {
    geo_restriction {
      restriction_type = "none"
      locations        = []
    }
  }

  origin {
    domain_name = aws_s3_bucket.soulmates.bucket_regional_domain_name
    origin_id   = aws_s3_bucket.soulmates.id

    s3_origin_config {
      origin_access_identity = aws_cloudfront_origin_access_identity.soulmates.cloudfront_access_identity_path
    }
  }

  origin {
    domain_name              = split("/", aws_lambda_function_url.soulmates_api.function_url)[2]
    origin_id                = "soulmates-api-lambda-origin"
    origin_access_control_id = aws_cloudfront_origin_access_control.soulmates_api.id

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
    target_origin_id       = aws_s3_bucket.soulmates.id
    viewer_protocol_policy = "redirect-to-https"
    compress               = true
    cache_policy_id        = data.aws_cloudfront_cache_policy.caching_optimized.id

    function_association {
      event_type   = "viewer-request"
      function_arn = aws_cloudfront_function.spa_rewrite.arn
    }
  }

  # the site's calls to the soulmates API, which send their own token and body hash, as the main site's do
  ordered_cache_behavior {
    path_pattern             = "/api/soulmates*"
    allowed_methods          = ["DELETE", "GET", "HEAD", "OPTIONS", "PATCH", "POST", "PUT"]
    cached_methods           = ["GET", "HEAD"]
    target_origin_id         = "soulmates-api-lambda-origin"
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
resource "aws_lambda_permission" "api_url_soulmates" {
  statement_id           = "AllowSoulmatesCloudFrontFunctionUrl"
  action                 = "lambda:InvokeFunctionUrl"
  function_name          = aws_lambda_function.api.function_name
  principal              = "cloudfront.amazonaws.com"
  source_arn             = aws_cloudfront_distribution.soulmates.arn
  function_url_auth_type = "AWS_IAM"
}

###DNS
resource "aws_route53_record" "soulmates_a" {
  zone_id = aws_route53_zone.main.zone_id
  name    = local.soulmates_name
  type    = "A"

  alias {
    name                   = aws_cloudfront_distribution.soulmates.domain_name
    zone_id                = aws_cloudfront_distribution.soulmates.hosted_zone_id
    evaluate_target_health = false
  }
}

resource "aws_route53_record" "soulmates_aaaa" {
  zone_id = aws_route53_zone.main.zone_id
  name    = local.soulmates_name
  type    = "AAAA"

  alias {
    name                   = aws_cloudfront_distribution.soulmates.domain_name
    zone_id                = aws_cloudfront_distribution.soulmates.hosted_zone_id
    evaluate_target_health = false
  }
}
