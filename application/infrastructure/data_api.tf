### DATA API
# The data API at data.atlas-of-us.com (apis/atlas-data-api): reference data and population statistics for
# organizations, over /v1 and /mcp, billed per call (documentation/architecture/data_api.md). Its own Lambda behind its
# own CloudFront, which shares the main site's certificate (*.atlas-of-us.com), WAF, and the /mcp edge function that
# readies a request for origin access control to sign (website_hosting.tf).
# Terraform creates the function from a placeholder and then ignores its code. Real code ships with
# apis/atlas-data-api/deploy.sh.
locals {
  data_api_name = "atlas-data-api"
  data_name     = "data.${local.website_name}"
}

resource "aws_lambda_function" "data_api" {
  function_name = local.data_api_name
  role          = aws_iam_role.data_api.arn
  runtime       = "provided.al2023"
  handler       = "bootstrap"
  architectures = ["arm64"]
  filename      = data.archive_file.data_api_placeholder.output_path
  memory_size   = 512
  timeout       = 30

  environment {
    # the graph, from the same SSM parameters as the api. The data API never needs Stripe
    variables = { for name, param in data.aws_ssm_parameter.api : name => param.value if name != "STRIPE_SECRET_KEY" }
  }

  # code is deployed outside terraform, don't roll it back to the placeholder
  lifecycle {
    ignore_changes = [filename, source_code_hash]
  }

  depends_on = [aws_cloudwatch_log_group.data_api]
}

data "archive_file" "data_api_placeholder" {
  type        = "zip"
  output_path = "${path.module}/.build/data_api_placeholder.zip"

  source {
    filename = "bootstrap"
    content  = "#!/bin/sh\necho 'placeholder, run apis/atlas-data-api/deploy.sh' >&2\nexit 1\n"
  }
}

resource "aws_cloudwatch_log_group" "data_api" {
  name              = "/aws/lambda/${local.data_api_name}"
  retention_in_days = 14
}

resource "aws_iam_role" "data_api" {
  name = "${local.data_api_name}-lambda"

  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "lambda.amazonaws.com" }
      Action    = "sts:AssumeRole"
    }]
  })
}

resource "aws_iam_role_policy_attachment" "data_api_logs" {
  role       = aws_iam_role.data_api.name
  policy_arn = "arn:aws:iam::aws:policy/service-role/AWSLambdaBasicExecutionRole"
}

# bedrock embeds what organizations search for
resource "aws_iam_role_policy" "data_api" {
  name = "${local.data_api_name}-access"
  role = aws_iam_role.data_api.id

  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect   = "Allow"
      Action   = ["bedrock:InvokeModel"]
      Resource = ["arn:aws:bedrock:*::foundation-model/amazon.titan-embed-text-v2:0"]
    }]
  })
}

# only CloudFront can call it, signed with origin access control
resource "aws_lambda_function_url" "data_api" {
  function_name      = aws_lambda_function.data_api.function_name
  authorization_type = "AWS_IAM"
}

resource "aws_cloudfront_origin_access_control" "data_api" {
  name                              = "${local.data_api_name}-url"
  description                       = "cloudfront signs its requests to the data api function URL"
  origin_access_control_origin_type = "lambda"
  signing_behavior                  = "always"
  signing_protocol                  = "sigv4"
}

resource "aws_lambda_permission" "data_api_url" {
  statement_id           = "AllowCloudFrontFunctionUrl"
  action                 = "lambda:InvokeFunctionUrl"
  function_name          = aws_lambda_function.data_api.function_name
  principal              = "cloudfront.amazonaws.com"
  source_arn             = aws_cloudfront_distribution.data_api.arn
  function_url_auth_type = "AWS_IAM"
}

resource "aws_lambda_permission" "data_api_invoke" {
  statement_id             = "AllowCloudFrontInvokeViaFunctionUrl"
  action                   = "lambda:InvokeFunction"
  function_name            = aws_lambda_function.data_api.function_name
  principal                = "cloudfront.amazonaws.com"
  source_arn               = aws_cloudfront_distribution.data_api.arn
  invoked_via_function_url = true
}

###CLOUDFRONT
resource "aws_cloudfront_distribution" "data_api" {
  depends_on      = [aws_acm_certificate_validation.cert]
  enabled         = true
  is_ipv6_enabled = true
  comment         = "The data API"
  http_version    = "http2"
  aliases         = [local.data_name]
  web_acl_id      = aws_wafv2_web_acl.cdn.arn

  restrictions {
    geo_restriction {
      restriction_type = "none"
      locations        = []
    }
  }

  origin {
    domain_name              = split("/", aws_lambda_function_url.data_api.function_url)[2]
    origin_id                = "data-api-lambda-origin"
    origin_access_control_id = aws_cloudfront_origin_access_control.data_api.id

    custom_origin_config {
      http_port              = 80
      https_port             = 443
      origin_protocol_policy = "https-only"
      origin_ssl_protocols   = ["TLSv1.2"]
      origin_read_timeout    = 30
    }
  }

  # everything goes to the data API, which answers /v1/* and /mcp. The edge function moves the caller's bearer into
  # x-atlas-token and adds the body's hash, as on the main site's /mcp
  default_cache_behavior {
    allowed_methods          = ["DELETE", "GET", "HEAD", "OPTIONS", "PATCH", "POST", "PUT"]
    cached_methods           = ["GET", "HEAD"]
    target_origin_id         = "data-api-lambda-origin"
    viewer_protocol_policy   = "https-only"
    compress                 = true
    cache_policy_id          = data.aws_cloudfront_cache_policy.caching_disabled.id
    origin_request_policy_id = data.aws_cloudfront_origin_request_policy.all_viewer_except_host.id

    lambda_function_association {
      event_type   = "origin-request"
      lambda_arn   = aws_lambda_function.mcp_edge.qualified_arn
      include_body = true
    }
  }

  viewer_certificate {
    acm_certificate_arn      = aws_acm_certificate.cert.arn
    ssl_support_method       = "sni-only"
    minimum_protocol_version = "TLSv1.2_2019"
  }
}

###DNS
resource "aws_route53_record" "data_a" {
  zone_id = aws_route53_zone.main.zone_id
  name    = local.data_name
  type    = "A"

  alias {
    name                   = aws_cloudfront_distribution.data_api.domain_name
    zone_id                = aws_cloudfront_distribution.data_api.hosted_zone_id
    evaluate_target_health = false
  }
}

resource "aws_route53_record" "data_aaaa" {
  zone_id = aws_route53_zone.main.zone_id
  name    = local.data_name
  type    = "AAAA"

  alias {
    name                   = aws_cloudfront_distribution.data_api.domain_name
    zone_id                = aws_cloudfront_distribution.data_api.hosted_zone_id
    evaluate_target_health = false
  }
}

###THE HOURLY USAGE REPORT
# five minutes past each hour, atlas-jobs sends the finished hours of calls to Stripe (jobs/usage_report.rs)
resource "aws_cloudwatch_event_rule" "usage_report" {
  name                = "usage-report"
  description         = "Sends the data API's usage to Stripe each hour"
  schedule_expression = "cron(5 * * * ? *)"
}

resource "aws_cloudwatch_event_target" "usage_report" {
  rule  = aws_cloudwatch_event_rule.usage_report.name
  arn   = aws_lambda_function.jobs.arn
  input = jsonencode({ kind = "usage_report", job = {} })
}

resource "aws_lambda_permission" "usage_report" {
  statement_id  = "AllowUsageReportSchedule"
  action        = "lambda:InvokeFunction"
  function_name = aws_lambda_function.jobs.function_name
  principal     = "events.amazonaws.com"
  source_arn    = aws_cloudwatch_event_rule.usage_report.arn
}
