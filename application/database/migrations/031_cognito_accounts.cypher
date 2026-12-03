// =============================================================================
// Atlas of Us — Migration 031: Cognito accounts
//
// Accounts live in the Cognito user pool (infrastructure/cognito.tf), and each
// account's Person holds its user's sub as cognitoSub. Run it after
// cognito_accounts.cypher (made by cognito_migration.py at the repo root) has
// linked every account, and before deploying the atlas-api that signs in with
// Cognito. Passwords are Cognito's, so the Person's own hash goes.
//
// Idempotent: safe to re-run.
// =============================================================================

CREATE CONSTRAINT person_cognito_sub IF NOT EXISTS FOR (p:Person) REQUIRE p.cognitoSub IS UNIQUE;

MATCH (p:Person) WHERE p.passwordHash IS NOT NULL
REMOVE p.passwordHash;
