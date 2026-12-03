### ACCOUNTS
# Atlas accounts live in a Cognito user pool. People sign in with their phone number and a password, through the api's
# /api/auth routes (the WAF's rate limits cover them). The api makes each user with its phone already verified by the
# api's own texted code (sms.tf), so Cognito sends no messages of its own. The access tokens the pool issues are what
# the api, and agents calling it, present.

resource "aws_cognito_user_pool" "accounts" {
  name = "atlas-of-us-accounts"

  username_attributes = ["phone_number"]
  user_pool_tier      = "ESSENTIALS"

  password_policy {
    minimum_length                   = 8
    require_lowercase                = false
    require_uppercase                = false
    require_numbers                  = false
    require_symbols                  = false
    temporary_password_validity_days = 1
  }

  # only the api makes users, with AdminCreateUser
  admin_create_user_config {
    allow_admin_create_user_only = true
  }

  # the api checks phones itself, and resets passwords with its own texted code
  account_recovery_setting {
    recovery_mechanism {
      name     = "admin_only"
      priority = 1
    }
  }

  schema {
    name                = "phone_number"
    attribute_data_type = "String"
    required            = true
    mutable             = true
    string_attribute_constraints {
      min_length = 1
      max_length = 20
    }
  }

  schema {
    name                = "email"
    attribute_data_type = "String"
    required            = true
    mutable             = true
    string_attribute_constraints {
      min_length = 3
      max_length = 320
    }
  }

  deletion_protection = "ACTIVE"

  tags = { project = "atlas-of-us" }
}

# the api's client. It signs people in with ADMIN_USER_PASSWORD_AUTH, which takes the api's IAM role, so the client has
# no secret and nothing outside the api can sign in through it
resource "aws_cognito_user_pool_client" "api" {
  name         = "atlas-api"
  user_pool_id = aws_cognito_user_pool.accounts.id

  generate_secret     = false
  explicit_auth_flows = ["ALLOW_ADMIN_USER_PASSWORD_AUTH", "ALLOW_REFRESH_TOKEN_AUTH"]

  access_token_validity  = 1
  id_token_validity      = 1
  refresh_token_validity = 30
  token_validity_units {
    access_token  = "hours"
    id_token      = "hours"
    refresh_token = "days"
  }

  enable_token_revocation       = true
  prevent_user_existence_errors = "ENABLED"
}

# the api makes users, sets their passwords, signs them in and out
resource "aws_iam_role_policy" "api_accounts" {
  name = "${local.api_name}-accounts"
  role = aws_iam_role.api.id

  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect = "Allow"
      Action = [
        "cognito-idp:AdminCreateUser",
        "cognito-idp:AdminDeleteUser",
        "cognito-idp:AdminSetUserPassword",
        "cognito-idp:AdminInitiateAuth",
        "cognito-idp:AdminUserGlobalSignOut",
      ]
      Resource = [aws_cognito_user_pool.accounts.arn]
    }]
  })
}