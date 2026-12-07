### DYNAMODB
# The operational records: what running the Atlas keeps beside the graph (atlas-shared's store.rs, and
# documentation/architecture/ADRs/hub_and_spokes.md). Each table is defined once, in dynamodb_tables.json, which the
# local stack reads too (application/local). On demand, with point-in-time recovery. Each Lambda's role reaches only
# the tables it uses.
locals {
  dynamodb_tables = jsondecode(file("${path.module}/dynamodb_tables.json"))

  # every table's ARN and its indexes', by table name
  dynamodb_arns = {
    for name, table in aws_dynamodb_table.operational : name => [table.arn, "${table.arn}/index/*"]
  }
  hub_tables  = [for name, table in local.dynamodb_tables : name if table.owner == "hub"]
  data_tables = [for name, table in local.dynamodb_tables : name if table.owner == "data"]
}

resource "aws_dynamodb_table" "operational" {
  for_each = local.dynamodb_tables

  name         = each.key
  billing_mode = "PAY_PER_REQUEST"
  hash_key     = each.value.key[0][0]
  range_key    = length(each.value.key) > 1 ? each.value.key[1][0] : null

  # every attribute a key or an index is on, once each
  dynamic "attribute" {
    for_each = { for a in concat(each.value.key, [for index in values(lookup(each.value, "indexes", {})) : index]...) : a[0] => a[1]... }
    content {
      name = attribute.key
      type = attribute.value[0]
    }
  }

  dynamic "global_secondary_index" {
    for_each = lookup(each.value, "indexes", {})
    content {
      name            = global_secondary_index.key
      hash_key        = global_secondary_index.value[0][0]
      range_key       = length(global_secondary_index.value) > 1 ? global_secondary_index.value[1][0] : null
      projection_type = "ALL"
    }
  }

  dynamic "ttl" {
    for_each = lookup(each.value, "ttl", null) == null ? [] : [each.value.ttl]
    content {
      attribute_name = ttl.value
      enabled        = true
    }
  }

  point_in_time_recovery {
    enabled = true
  }

  tags = {
    owner = each.value.owner
    # tag values take letters, numbers, spaces and _ . : / = + - @ alone
    about = replace(each.value.about, "/[^\\p{L}\\p{Z}\\p{N}_.:/=+@-]/", "")
  }
}

locals {
  dynamodb_read  = ["dynamodb:GetItem", "dynamodb:BatchGetItem", "dynamodb:Query", "dynamodb:Scan"]
  dynamodb_write = ["dynamodb:PutItem", "dynamodb:UpdateItem", "dynamodb:DeleteItem", "dynamodb:BatchWriteItem"]
}

# atlas-api: the hub's tables
resource "aws_iam_role_policy" "api_dynamodb" {
  name = "${local.api_name}-dynamodb"
  role = aws_iam_role.api.id

  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect   = "Allow"
      Action   = concat(local.dynamodb_read, local.dynamodb_write)
      Resource = flatten([for name in local.hub_tables : local.dynamodb_arns[name]])
    }]
  })
}

# atlas-jobs: accounts and flags for paid writes and jobs, and the data spoke's tables for the usage report
resource "aws_iam_role_policy" "jobs_dynamodb" {
  name = "atlas-jobs-dynamodb"
  role = aws_iam_role.jobs.id

  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect   = "Allow"
      Action   = concat(local.dynamodb_read, local.dynamodb_write)
      Resource = flatten([for name in ["atlas-accounts", "atlas-flags", "atlas-organization-accounts", "atlas-usage"] : local.dynamodb_arns[name]])
    }]
  })
}

# atlas-data-api: the data spoke's tables, and reading accounts to find who's signed in
resource "aws_iam_role_policy" "data_api_dynamodb" {
  name = "${local.data_api_name}-dynamodb"
  role = aws_iam_role.data_api.id

  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Effect   = "Allow"
        Action   = concat(local.dynamodb_read, local.dynamodb_write)
        Resource = flatten([for name in local.data_tables : local.dynamodb_arns[name]])
      },
      {
        Effect   = "Allow"
        Action   = local.dynamodb_read
        Resource = local.dynamodb_arns["atlas-accounts"]
      },
    ]
  })
}

# atlas-business-api and atlas-soulmates-api: reading accounts to find who's signed in
resource "aws_iam_role_policy" "spoke_api_dynamodb" {
  for_each = { business = aws_iam_role.business_api.id, soulmates = aws_iam_role.soulmates_api.id }

  name = "atlas-${each.key}-api-dynamodb"
  role = each.value

  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect   = "Allow"
      Action   = local.dynamodb_read
      Resource = local.dynamodb_arns["atlas-accounts"]
    }]
  })
}
