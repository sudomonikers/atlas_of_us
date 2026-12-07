### OBSERVABILITY
# Traces, alarms and a dashboard for each app (documentation/architecture/ADRs/observability.md). Each Lambda traces
# actively (tracing_config on each function), and atlas-shared's telemetry sends the code's spans to X-Ray and writes
# metrics as log lines in the AtlasOfUs namespace. Alarms email and text through the atlas-alarms topic. The email
# subscription is confirmed once from the email it sends. Texts to a US number go out from an origination identity of
# the account's own, such as a registered toll-free number in End User Messaging, once the account is out of the SMS
# sandbox.
locals {
  metrics_namespace = "AtlasOfUs"
  alarm_email       = "sudomonikers@gmail.com"
  alarm_phone       = "+14403849525"

  # every Lambda, by its function name, with its role
  traced_functions = {
    (local.api_name)           = aws_iam_role.api.name
    (local.jobs_name)          = aws_iam_role.jobs.name
    (local.data_api_name)      = aws_iam_role.data_api.name
    (local.business_api_name)  = aws_iam_role.business_api.name
    (local.soulmates_api_name) = aws_iam_role.soulmates_api.name
  }
  apis = [local.api_name, local.data_api_name, local.business_api_name, local.soulmates_api_name]

  # the apps of the architecture diagram's Apps tab, each with its functions and CloudFront distribution
  apps = {
    hub       = { title = "Hub", functions = [local.api_name, local.jobs_name], distribution = aws_cloudfront_distribution.cdn.id }
    data      = { title = "Data", functions = [local.data_api_name], distribution = aws_cloudfront_distribution.data_api.id }
    business  = { title = "Business", functions = [local.business_api_name], distribution = aws_cloudfront_distribution.business.id }
    soulmates = { title = "Soulmates", functions = [local.soulmates_api_name], distribution = aws_cloudfront_distribution.soulmates.id }
  }
}

# each Lambda sends its traces and spans to X-Ray
resource "aws_iam_role_policy_attachment" "xray" {
  for_each   = local.traced_functions
  role       = each.value
  policy_arn = "arn:aws:iam::aws:policy/AWSXRayDaemonWriteAccess"
}

### ALARMS
resource "aws_sns_topic" "alarms" {
  name = "atlas-alarms"
}

resource "aws_sns_topic_subscription" "alarms_email" {
  topic_arn = aws_sns_topic.alarms.arn
  protocol  = "email"
  endpoint  = local.alarm_email
}

resource "aws_sns_topic_subscription" "alarms_sms" {
  topic_arn = aws_sns_topic.alarms.arn
  protocol  = "sms"
  endpoint  = local.alarm_phone
}

# a Lambda that failed: a crash or timeout, rather than an error it answered with
resource "aws_cloudwatch_metric_alarm" "lambda_errors" {
  for_each            = local.traced_functions
  alarm_name          = "${each.key}-errors"
  alarm_description   = "${each.key} failed an invocation"
  namespace           = "AWS/Lambda"
  metric_name         = "Errors"
  dimensions          = { FunctionName = each.key }
  statistic           = "Sum"
  period              = 300
  evaluation_periods  = 1
  comparison_operator = "GreaterThanThreshold"
  threshold           = 0
  treat_missing_data  = "notBreaching"
  alarm_actions       = [aws_sns_topic.alarms.arn]
  ok_actions          = [aws_sns_topic.alarms.arn]
}

# an API that answered with a 5xx status (atlas_shared::telemetry::server_error)
resource "aws_cloudwatch_metric_alarm" "server_errors" {
  for_each            = toset(local.apis)
  alarm_name          = "${each.key}-server-errors"
  alarm_description   = "${each.key} answered with a server error"
  namespace           = local.metrics_namespace
  metric_name         = "ServerErrors"
  dimensions          = { Service = each.key }
  statistic           = "Sum"
  period              = 300
  evaluation_periods  = 1
  comparison_operator = "GreaterThanThreshold"
  threshold           = 0
  treat_missing_data  = "notBreaching"
  alarm_actions       = [aws_sns_topic.alarms.arn]
  ok_actions          = [aws_sns_topic.alarms.arn]
}

# an API Lambda turned away for lack of concurrency, which people see as an error. atlas-jobs waits its turn instead
resource "aws_cloudwatch_metric_alarm" "api_throttles" {
  alarm_name          = "atlas-api-throttles"
  alarm_description   = "An API's Lambda was throttled"
  evaluation_periods  = 1
  comparison_operator = "GreaterThanThreshold"
  threshold           = 0
  treat_missing_data  = "notBreaching"
  alarm_actions       = [aws_sns_topic.alarms.arn]
  ok_actions          = [aws_sns_topic.alarms.arn]

  metric_query {
    id          = "throttles"
    expression  = "SELECT SUM(Throttles) FROM SCHEMA(\"AWS/Lambda\", FunctionName) WHERE FunctionName != '${local.jobs_name}'"
    period      = 300
    return_data = true
  }
}

# a job or event that failed both tries and was parked
resource "aws_cloudwatch_metric_alarm" "jobs_failed" {
  alarm_name          = "${local.jobs_name}-failed"
  alarm_description   = "A job or event is parked in ${aws_sqs_queue.jobs_failed.name}, to send again once fixed"
  namespace           = "AWS/SQS"
  metric_name         = "ApproximateNumberOfMessagesVisible"
  dimensions          = { QueueName = aws_sqs_queue.jobs_failed.name }
  statistic           = "Maximum"
  period              = 300
  evaluation_periods  = 1
  comparison_operator = "GreaterThanThreshold"
  threshold           = 0
  treat_missing_data  = "notBreaching"
  alarm_actions       = [aws_sns_topic.alarms.arn]
  ok_actions          = [aws_sns_topic.alarms.arn]
}

# a rule on the bus, or the usage schedule, that couldn't invoke atlas-jobs
resource "aws_cloudwatch_metric_alarm" "rules_failed" {
  alarm_name          = "atlas-events-failed-invocations"
  alarm_description   = "An EventBridge rule couldn't invoke its target"
  evaluation_periods  = 1
  comparison_operator = "GreaterThanThreshold"
  threshold           = 0
  treat_missing_data  = "notBreaching"
  alarm_actions       = [aws_sns_topic.alarms.arn]
  ok_actions          = [aws_sns_topic.alarms.arn]

  metric_query {
    id          = "failed"
    expression  = "SELECT SUM(FailedInvocations) FROM \"AWS/Events\""
    period      = 300
    return_data = true
  }
}

# a request DynamoDB turned away, on any table
resource "aws_cloudwatch_metric_alarm" "dynamodb_throttled" {
  alarm_name          = "atlas-dynamodb-throttled"
  alarm_description   = "DynamoDB throttled a request"
  evaluation_periods  = 1
  comparison_operator = "GreaterThanThreshold"
  threshold           = 0
  treat_missing_data  = "notBreaching"
  alarm_actions       = [aws_sns_topic.alarms.arn]
  ok_actions          = [aws_sns_topic.alarms.arn]

  metric_query {
    id          = "throttled"
    expression  = "SELECT SUM(ThrottledRequests) FROM \"AWS/DynamoDB\""
    period      = 300
    return_data = true
  }
}

### DASHBOARDS
# one for each app: its Lambdas, server errors and CloudFront distribution, and for the hub, its jobs, events, Bedrock
# and DynamoDB
locals {
  # a Lambda's calls and failures, and how long it takes
  function_widgets = { for name in flatten([for app in local.apps : app.functions]) : name => [
    {
      type = "metric", width = 12, height = 6
      properties = {
        title = "${name}: invocations", region = local.region, stat = "Sum", period = 300, view = "timeSeries"
        metrics = [
          ["AWS/Lambda", "Invocations", "FunctionName", name],
          [".", "Errors", ".", "."],
          [".", "Throttles", ".", "."],
          [local.metrics_namespace, "ServerErrors", "Service", name],
        ]
      }
    },
    {
      type = "metric", width = 12, height = 6
      properties = {
        title = "${name}: duration (ms)", region = local.region, period = 300, view = "timeSeries"
        metrics = [
          ["AWS/Lambda", "Duration", "FunctionName", name, { stat = "p50", label = "p50" }],
          ["...", { stat = "p95", label = "p95" }],
          ["...", { stat = "Maximum", label = "max" }],
        ]
      }
    },
  ] }

  # a site's requests and error rates, which CloudFront keeps in us-east-1
  distribution_widget = { for key, app in local.apps : key => {
    type = "metric", width = 24, height = 6
    properties = {
      title = "${app.title} site: CloudFront", region = "us-east-1", period = 300, view = "timeSeries"
      metrics = [
        ["AWS/CloudFront", "Requests", "DistributionId", app.distribution, "Region", "Global", { stat = "Sum" }],
        [".", "4xxErrorRate", ".", ".", ".", ".", { stat = "Average", yAxis = "right" }],
        [".", "5xxErrorRate", ".", ".", ".", ".", { stat = "Average", yAxis = "right" }],
      ]
    }
  } }

  # a Metrics Insights query, one line for each group
  query_widget = { for name, query in {
    events           = ["Events published", "SELECT SUM(Events) FROM SCHEMA(${local.metrics_namespace}, Event) GROUP BY Event"]
    jobs             = ["Jobs and handlers run", "SELECT COUNT(JobDuration) FROM SCHEMA(${local.metrics_namespace}, Job) GROUP BY Job"]
    job_duration     = ["Job and handler duration (ms, average)", "SELECT AVG(JobDuration) FROM SCHEMA(${local.metrics_namespace}, Job) GROUP BY Job"]
    bedrock_input    = ["Bedrock input tokens", "SELECT SUM(BedrockInputTokens) FROM SCHEMA(${local.metrics_namespace}, Model) GROUP BY Model"]
    bedrock_output   = ["Bedrock output tokens", "SELECT SUM(BedrockOutputTokens) FROM SCHEMA(${local.metrics_namespace}, Model) GROUP BY Model"]
    dynamodb_read    = ["DynamoDB reads (capacity units)", "SELECT SUM(ConsumedReadCapacityUnits) FROM SCHEMA(\"AWS/DynamoDB\", TableName) GROUP BY TableName"]
    dynamodb_written = ["DynamoDB writes (capacity units)", "SELECT SUM(ConsumedWriteCapacityUnits) FROM SCHEMA(\"AWS/DynamoDB\", TableName) GROUP BY TableName"]
    } : name => {
    type = "metric", width = 12, height = 6
    properties = {
      title   = query[0], region = local.region, period = 300, view = "timeSeries", stat = "Sum"
      metrics = [[{ expression = query[1], id = name, label = "" }]]
    }
  } }

  failed_queue_widget = {
    type = "metric", width = 12, height = 6
    properties = {
      title = "Failed jobs and events, waiting", region = local.region, period = 300, view = "timeSeries"
      metrics = [
        ["AWS/SQS", "ApproximateNumberOfMessagesVisible", "QueueName", aws_sqs_queue.jobs_failed.name, { stat = "Maximum" }],
        ["AWS/Events", "FailedInvocations", { stat = "Sum", label = "Rules that couldn't invoke atlas-jobs" }],
      ]
    }
  }

  dashboards = {
    hub = concat(
      [local.distribution_widget["hub"]],
      local.function_widgets[local.api_name],
      local.function_widgets[local.jobs_name],
      [
        local.query_widget["jobs"], local.query_widget["job_duration"],
        local.query_widget["events"], local.failed_queue_widget,
        local.query_widget["bedrock_input"], local.query_widget["bedrock_output"],
        local.query_widget["dynamodb_read"], local.query_widget["dynamodb_written"],
      ],
    )
    data      = concat([local.distribution_widget["data"]], local.function_widgets[local.data_api_name])
    business  = concat([local.distribution_widget["business"]], local.function_widgets[local.business_api_name])
    soulmates = concat([local.distribution_widget["soulmates"]], local.function_widgets[local.soulmates_api_name])
  }
}

resource "aws_cloudwatch_dashboard" "app" {
  for_each       = local.dashboards
  dashboard_name = "atlas-${each.key}"
  dashboard_body = jsonencode({ widgets = each.value })
}
