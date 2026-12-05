// =============================================================================
// Atlas of Us — Migration 036: the operational records leave the graph
//
// Accounts, one-time codes, checkouts, job locks, the Bedrock switch, keys,
// usage, settings, feedback, email replies and organization accounts live in
// DynamoDB (documentation/architecture/ADRs/hub_and_spokes.md), copied there by
// 035_operational_records.py. This removes them from the graph: their nodes,
// the account properties on Person and Organization, MEMBER_OF, and the
// constraints and indexes that were theirs. It also drops the constraints of
// BodyStructure and SchoolSubject, which have no nodes.
//
// Run it after deploying the atlas-api, atlas-jobs and atlas-data-api that read
// DynamoDB.
//
// Idempotent: safe to re-run.
// =============================================================================

// -----------------------------------------------------------------------------
// The operational nodes
// -----------------------------------------------------------------------------

MATCH (n:PhoneCode) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 1000 ROWS;
MATCH (n:Checkout) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 1000 ROWS;
MATCH (n:JobRunning) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 1000 ROWS;
MATCH (n:BedrockCutoff) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 1000 ROWS;
MATCH (n:ApiKey) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 1000 ROWS;
MATCH (n:OrganizationKey) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 1000 ROWS;
MATCH (n:Usage) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 1000 ROWS;
MATCH (n:PersonConfig) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 1000 ROWS;
MATCH (n:EmailReply) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 1000 ROWS;
MATCH (n:Feedback) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 1000 ROWS;

MATCH (:Person)-[m:MEMBER_OF]->(:Organization) CALL (m) { DELETE m } IN TRANSACTIONS OF 1000 ROWS;

// -----------------------------------------------------------------------------
// Account properties
// -----------------------------------------------------------------------------

MATCH (p:Person)
CALL (p) {
    REMOVE p.cognitoSub, p.admin, p.credits, p.subscribedUntil, p.stripeCustomerId, p.stripeSubscriptionId, p.lock,
           p.abilitiesSummaryAskedAt, p.abilitiesSummaryFailedAt, p.abilitiesSummaryCharged,
           p.overallSummaryAskedAt, p.overallSummaryFailedAt, p.overallSummaryCharged,
           p.personalityReportAskedAt, p.personalityReportFailedAt, p.personalityReportCharged,
           p.resumeImportAskedAt, p.resumeImportFailedAt, p.resumeImportCharged,
           p.socialImportAskedAt, p.socialImportFailedAt
} IN TRANSACTIONS OF 1000 ROWS;

MATCH (o:Organization)
WHERE o.status IS NOT NULL OR o.stripeCustomerId IS NOT NULL OR o.lock IS NOT NULL
CALL (o) {
    REMOVE o.status, o.requestedAt, o.verifiedAt, o.stripeCustomerId, o.stripeSubscriptionId, o.stripeSubscriptionItemId, o.lock
} IN TRANSACTIONS OF 1000 ROWS;

// -----------------------------------------------------------------------------
// Constraints and indexes
// -----------------------------------------------------------------------------

DROP CONSTRAINT person_cognito_sub IF EXISTS;
DROP CONSTRAINT phone_code_phone IF EXISTS;
DROP CONSTRAINT checkout_id IF EXISTS;
DROP CONSTRAINT jobrunning_id_unique IF EXISTS;
DROP CONSTRAINT api_key_hash IF EXISTS;
DROP CONSTRAINT api_key_id IF EXISTS;
DROP CONSTRAINT organization_key_hash IF EXISTS;
DROP CONSTRAINT organization_key_id IF EXISTS;
DROP CONSTRAINT usage_id IF EXISTS;
DROP INDEX usage_reported_at IF EXISTS;
DROP INDEX organization_status IF EXISTS;
DROP CONSTRAINT bodystructure_code_unique IF EXISTS;
DROP CONSTRAINT bodystructure_id_unique IF EXISTS;
DROP CONSTRAINT school_subject_id IF EXISTS;
DROP CONSTRAINT school_subject_name IF EXISTS;
