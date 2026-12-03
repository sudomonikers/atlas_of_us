# ADR: Accounts in an Amazon Cognito user pool

**Status:** Accepted, 2 Dec 2026
**Where it lives:** `application/infrastructure/cognito.tf`, `application/apis/atlas-api/src/auth/` (`cognito.rs` for the
pool, `mod.rs` for the routes), each UI's auth calls (`atlas-of-us-ui/src/auth/api.ts`, and `src/api.ts` in the
business and soulmates UIs), and `application/database/migrations/031_cognito_accounts.cypher`

## Context
Agents and companies are to reach Atlas data through MCP (see `agent_and_company_access.md` and
`mcp_server_plan.md` at the repo root). Agent clients and Amazon Bedrock AgentCore Gateway authenticate callers with
OAuth tokens from an OpenID Connect provider, and check them against the provider's published keys. The api signed its
own HS256 tokens with a shared secret, which nothing outside the api can check.

People sign in to three sites (atlas-of-us.com, business and soulmates) with their phone number and a password, and
sign up with a code texted to their phone through End User Messaging Notify, which needs no carrier registration of
our own.

## Decision
**Accounts live in a Cognito user pool, and the api stays the only way in.**

- **The pool** signs people in with their phone number (`username_attributes = ["phone_number"]`) and a password of 8
  characters or more. Only the api makes users, and Cognito sends no messages.
- **The api's client** allows `ADMIN_USER_PASSWORD_AUTH` and refresh tokens, and has no secret. Signing in takes the
  api's IAM role, so the client can't be used from anywhere else, and the WAF's rate limits on `/api/auth` cover every
  sign in.
- **Signing up:** the api checks the texted code, makes the Cognito user with its phone verified and its password set,
  makes the Person with the user's `sub` as `cognitoSub`, and signs them in. A Person that can't be made takes its
  Cognito user with it.
- **Signing in** gives back an access token (an hour), a refresh token (30 days), the Person and their settings.
  `POST /auth/refresh` gets the next access token, and `POST /auth/logout` revokes the refresh token.
- **Resetting a password** texts a code to the account's phone (`POST /auth/send-reset-code`). With it,
  `POST /auth/reset-password` sets the new password, signs them out everywhere, and signs them in.
- **Every request** carries the access token in `x-atlas-token`, since CloudFront signs its requests to the api in
  `Authorization`. The api checks it against the pool's published keys, its issuer, `token_use` and `client_id`, and
  finds the Person by `cognitoSub`.
- **The UIs** keep both tokens. A request refused with a 401 gets the next access token and is sent once more, and a
  refresh token that no longer works logs them out.

## Alternatives considered
- **The UIs signing in with Cognito directly** (Amplify Auth, or Cognito's managed login pages). Each UI would carry
  the pool's configuration and its own sign in code, signup would still go through the api to check the code and make
  the Person, and the WAF's rate limits wouldn't cover signing in.
- **Cognito sending the codes.** Its SMS needs an origination identity of our own, such as a registered toll-free
  number. Notify sends codes with none.
- **Keeping the api's own tokens, signed with RS256 and published as an OpenID Connect provider.** Less to change, but
  the api would keep owning password storage, and gain no revocation, MFA or passkeys.

## Consequences
**What it gives us**
- **Tokens anything can check** against the pool's keys: AgentCore Gateway's `CUSTOM_JWT` authorizer, and agents.
- **Cognito keeps passwords** and locks out repeated wrong ones.
- **Logging out ends the session**, and resetting a password ends every other one.
- **Forgotten passwords can be reset.**

**What it costs**
- **Every api environment needs the pool:** `COGNITO_USER_POOL_ID` and `COGNITO_CLIENT_ID`, and AWS credentials that
  can make users and sign them in. Running the api locally uses the same pool as the graph it points at.
- **Access tokens run out within the hour.** The UIs refresh them. A token pasted into `skills_import` or
  `topics_import` lasts an hour, and those tools pick up where they left off with a new one.
- **A phone number change** would have to change it in Cognito and on the Person together.
