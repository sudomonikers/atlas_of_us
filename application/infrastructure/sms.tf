### SMS
# Text messages go out through AWS End User Messaging Notify: AWS's own senders and pre-approved templates for one-time
# codes, so there's no phone number or carrier registration of our own. The api makes and checks each code, and Notify
# only sends it. The aws provider has no Notify resources, so this one is awscc's (CloudFormation's).
#
# The Basic tier sends up to 200 codes a day, one a second, to the countries enabled below. Advanced lifts those limits
# after a review (a tier upgrade, outside terraform). Notify's monthly spend limit is separate from other SMS spend.

resource "awscc_smsvoice_notify_configuration" "codes" {
  display_name = "Atlas of Us" # the brand in every message, at most 15 characters
  use_case     = "CODE_VERIFICATION"
  # "Atlas of Us: your one-time passcode is {code}. This code expires in {time} minutes. Please do not share this
  # message. Sent by Notify."
  default_template_id = "notify-code-verification-english-008"
  enabled_channels    = ["SMS"]
  enabled_countries   = ["US", "CA"]

  tags = [{ key = "project", value = "atlas-of-us" }]
}

# made with the cli before it was in terraform
import {
  to = awscc_smsvoice_notify_configuration.codes
  id = "arn:aws:sms-voice:us-east-1:145880140878:notify-configuration/notify-4e29845f2a4b48e9889ad4cbad84d90a"
}

# the api sends codes through it
resource "aws_iam_role_policy" "api_sms" {
  name = "${local.api_name}-sms"
  role = aws_iam_role.api.id

  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect   = "Allow"
      Action   = ["sms-voice:SendNotifyTextMessage"]
      Resource = [awscc_smsvoice_notify_configuration.codes.notify_configuration_arn]
    }]
  })
}
