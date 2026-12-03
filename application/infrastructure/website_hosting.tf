###ROUTE 53
# Create the hosted zone
# Use existing domain registration (assuming domain is registered)
resource "aws_route53_zone" "main" {
  name = local.website_name
}

# Create NS records to point to the hosted zone
resource "aws_route53_record" "ns" {
  allow_overwrite = true
  name            = local.website_name
  ttl             = 30
  type            = "NS"
  zone_id         = aws_route53_zone.main.zone_id

  records = aws_route53_zone.main.name_servers
}
# Create SOA record
resource "aws_route53_record" "soa" {
  allow_overwrite = true
  name            = local.website_name
  type            = "SOA"
  ttl             = 30
  zone_id         = aws_route53_zone.main.zone_id

  records = [
    "${aws_route53_zone.main.name_servers[0]}. awsdns-hostmaster.amazon.com. 1 7200 900 1209600 86400"
  ]
}

# Create A record for the domain pointing to CloudFront
resource "aws_route53_record" "website_a" {
  zone_id = aws_route53_zone.main.zone_id
  name    = local.website_name
  type    = "A"

  alias {
    name                   = aws_cloudfront_distribution.cdn.domain_name
    zone_id                = aws_cloudfront_distribution.cdn.hosted_zone_id
    evaluate_target_health = false
  }
}

# Create AAAA record for IPv6
resource "aws_route53_record" "website_aaaa" {
  zone_id = aws_route53_zone.main.zone_id
  name    = local.website_name
  type    = "AAAA"

  alias {
    name                   = aws_cloudfront_distribution.cdn.domain_name
    zone_id                = aws_cloudfront_distribution.cdn.hosted_zone_id
    evaluate_target_health = false
  }
}

### TXT Records for Domain Ownership Verification
resource "aws_route53_record" "txt_apex" {
  name    = "_.${local.website_name}"
  zone_id = aws_route53_zone.main.zone_id
  ttl     = 900
  type    = "TXT"
  records = ["${aws_cloudfront_distribution.cdn.domain_name}_cname.${local.website_name}"]
}

resource "aws_route53_record" "txt_wildcard" {
  name    = "_*.${local.website_name}"
  zone_id = aws_route53_zone.main.zone_id
  ttl     = 900
  type    = "TXT"
  records = [aws_cloudfront_distribution.cdn.domain_name]
}

###S3 BUCKET
resource "aws_s3_bucket" "bucket" {
  bucket        = local.ui_bucket_name
  force_destroy = true
}

resource "aws_s3_bucket_public_access_block" "bucket" {
  bucket = aws_s3_bucket.bucket.id

  block_public_acls       = false
  block_public_policy     = false
  ignore_public_acls      = false
  restrict_public_buckets = false
}

resource "aws_s3_bucket_website_configuration" "hosting" {
  bucket = aws_s3_bucket.bucket.id

  index_document {
    suffix = "index.html"
  }

  error_document {
    key = "error.html"
  }
}

###SSL CERT
# Create the certificate
resource "aws_acm_certificate" "cert" {
  provider = aws.us_east_1

  domain_name               = local.website_name
  subject_alternative_names = ["*.${local.website_name}"]
  validation_method         = "DNS"

  lifecycle {
    create_before_destroy = true
  }
}

# Certificate validation records
resource "aws_route53_record" "cert_validation" {
  for_each = {
    for dvo in aws_acm_certificate.cert.domain_validation_options : dvo.domain_name => {
      name   = dvo.resource_record_name
      record = dvo.resource_record_value
      type   = dvo.resource_record_type
    }
  }

  allow_overwrite = true
  name            = each.value.name
  records         = [each.value.record]
  ttl             = 60
  type            = each.value.type
  zone_id         = aws_route53_zone.main.zone_id
}

resource "aws_acm_certificate_validation" "cert" {
  provider = aws.us_east_1

  certificate_arn         = aws_acm_certificate.cert.arn
  validation_record_fqdns = [for record in aws_route53_record.cert_validation : record.fqdn]
}

###CLOUDFRONT
resource "aws_cloudfront_origin_access_identity" "oai" {
  comment = "OAI for S3 bucket"
}

# client side routes (no file extension) serve index.html. done per request instead of with
# custom_error_response, which would also swallow the API's 403/404s on the /api/* behavior
resource "aws_cloudfront_function" "spa_rewrite" {
  name    = "atlas-of-us-spa-rewrite"
  runtime = "cloudfront-js-2.0"
  publish = true
  code    = <<-EOT
    function handler(event) {
      var request = event.request;
      if (!request.uri.split('/').pop().includes('.')) {
        request.uri = '/index.html';
      }
      return request;
    }
  EOT
}

# the /mcp behavior's origin request. CloudFront signs its requests to the api in
# Authorization with origin access control, and the signature needs the body's SHA-256 in x-amz-content-sha256, which
# the web app sends itself and MCP clients don't. This adds it, and moves the agent's `Authorization: Bearer` into
# x-atlas-token, where the api reads it. Lambda@Edge runs from us-east-1, and CloudFront needs a published version
data "archive_file" "mcp_edge" {
  type        = "zip"
  output_path = "${path.module}/.build/mcp_origin_request.zip"

  source {
    filename = "mcp_origin_request.js"
    content  = <<-EOT
      const crypto = require('crypto');

      exports.handler = async (event) => {
        const request = event.Records[0].cf.request;

        const auth = request.headers['authorization'];
        if (auth && auth[0].value.startsWith('Bearer ')) {
          request.headers['x-atlas-token'] = [{ key: 'x-atlas-token', value: auth[0].value.slice(7).trim() }];
        }

        // CloudFront hands over at most 1 MB of the body. MCP requests are far smaller
        if (request.body && request.body.inputTruncated) {
          return { status: '413', statusDescription: 'Payload Too Large', body: 'That request is too large.' };
        }
        const data = request.body && request.body.data ? request.body.data : '';
        const body = Buffer.from(data, request.body && request.body.encoding === 'base64' ? 'base64' : 'utf8');
        request.headers['x-amz-content-sha256'] = [
          { key: 'x-amz-content-sha256', value: crypto.createHash('sha256').update(body).digest('hex') },
        ];
        return request;
      };
    EOT
  }
}

resource "aws_lambda_function" "mcp_edge" {
  provider         = aws.us_east_1
  function_name    = "atlas-of-us-mcp-origin-request"
  role             = aws_iam_role.mcp_edge.arn
  runtime          = "nodejs20.x"
  handler          = "mcp_origin_request.handler"
  filename         = data.archive_file.mcp_edge.output_path
  source_code_hash = data.archive_file.mcp_edge.output_base64sha256
  memory_size      = 128
  timeout          = 5
  publish          = true
}

resource "aws_iam_role" "mcp_edge" {
  name = "atlas-of-us-mcp-origin-request"

  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = ["lambda.amazonaws.com", "edgelambda.amazonaws.com"] }
      Action    = "sts:AssumeRole"
    }]
  })
}

# logs go to /aws/lambda/us-east-1.atlas-of-us-mcp-origin-request in the region of the edge that ran it
resource "aws_iam_role_policy_attachment" "mcp_edge_logs" {
  role       = aws_iam_role.mcp_edge.name
  policy_arn = "arn:aws:iam::aws:policy/service-role/AWSLambdaBasicExecutionRole"
}

# the old /mcp viewer-request function, kept for one apply so the distribution moves to the Lambda@Edge function
# before this is deleted (CloudFront won't delete a function a distribution still uses). Remove it after that apply
resource "aws_cloudfront_function" "mcp_auth" {
  name    = "atlas-of-us-mcp-auth"
  runtime = "cloudfront-js-2.0"
  publish = true
  code    = <<-EOT
    function handler(event) {
      var request = event.request;
      var auth = request.headers['authorization'];
      if (auth && auth.value.indexOf('Bearer ') === 0) {
        request.headers['x-atlas-token'] = { value: auth.value.substring(7).trim() };
      }
      return request;
    }
  EOT
}

resource "aws_cloudfront_distribution" "cdn" {
  depends_on          = [aws_acm_certificate_validation.cert]
  enabled             = true
  is_ipv6_enabled     = true
  comment             = "CloudFront distribution for my S3 bucket"
  default_root_object = "index.html"
  http_version        = "http2" # safari reuses http/3 (quic) connections that went idle and its requests on them fail with no response
  aliases             = [local.website_name]
  web_acl_id          = aws_wafv2_web_acl.cdn.arn

  restrictions {
    geo_restriction {
      restriction_type = "none"
      locations        = []
    }
  }

  origin {
    domain_name = aws_s3_bucket.bucket.bucket_regional_domain_name
    origin_id   = aws_s3_bucket.bucket.id

    s3_origin_config {
      origin_access_identity = aws_cloudfront_origin_access_identity.oai.cloudfront_access_identity_path
    }
  }

  # the API lambda. same origin as the UI, so it calls relative /api paths like it does against the vite proxy locally.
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

  # CachingOptimized honors the Cache-Control the deploy script sets (immutable for /assets, no-cache for
  # index.html) and lets CloudFront gzip/brotli the JS and CSS
  default_cache_behavior {
    allowed_methods        = ["GET", "HEAD"]
    cached_methods         = ["GET", "HEAD"]
    target_origin_id       = aws_s3_bucket.bucket.id
    viewer_protocol_policy = "redirect-to-https"
    compress               = true
    cache_policy_id        = data.aws_cloudfront_cache_policy.caching_optimized.id

    function_association {
      event_type   = "viewer-request"
      function_arn = aws_cloudfront_function.spa_rewrite.arn
    }
  }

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

  # the MCP server for people's agents (documentation/architecture/mcp.md)
  ordered_cache_behavior {
    path_pattern             = "/mcp"
    allowed_methods          = ["DELETE", "GET", "HEAD", "OPTIONS", "PATCH", "POST", "PUT"]
    cached_methods           = ["GET", "HEAD"]
    target_origin_id         = "api-lambda-origin"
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

  # shared profile links. The api answers with a preview card for sites that don't run javascript, then sends people to /u/
  ordered_cache_behavior {
    path_pattern             = "/share/*"
    allowed_methods          = ["GET", "HEAD"]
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

# S3 bucket policy to allow CloudFront access
resource "aws_s3_bucket_policy" "bucket" {
  bucket = aws_s3_bucket.bucket.id

  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Sid    = "AllowCloudFrontAccess"
        Effect = "Allow"
        Principal = {
          AWS = aws_cloudfront_origin_access_identity.oai.iam_arn
        }
        Action   = "s3:GetObject"
        Resource = "${aws_s3_bucket.bucket.arn}/*"
      }
    ]
  })
}

data "aws_cloudfront_cache_policy" "caching_optimized" {
  name = "Managed-CachingOptimized"
}

data "aws_cloudfront_cache_policy" "caching_disabled" {
  name = "Managed-CachingDisabled"
}

data "aws_cloudfront_origin_request_policy" "all_viewer_except_host" {
  name = "Managed-AllViewerExceptHostHeader"
}
