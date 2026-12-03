// =============================================================================
// Atlas of Us — Migration 033: the data API
//
// Organizations hold accounts on the data API (documentation/architecture/data_api.md).
// An organization's keys are OrganizationKeys found by the hash of the key, and
// each key's calls are counted per hour in a Usage whose id is `<key id>@<hour>`,
// which the hourly usage report finds by reportedAt. Run it before deploying
// atlas-data-api and the atlas-api with organization accounts.
//
// Idempotent: safe to re-run.
// =============================================================================

CREATE CONSTRAINT organization_key_id IF NOT EXISTS FOR (k:OrganizationKey) REQUIRE k.id IS UNIQUE;
CREATE CONSTRAINT organization_key_hash IF NOT EXISTS FOR (k:OrganizationKey) REQUIRE k.hash IS UNIQUE;
CREATE CONSTRAINT usage_id IF NOT EXISTS FOR (u:Usage) REQUIRE u.id IS UNIQUE;
CREATE INDEX usage_reported_at IF NOT EXISTS FOR (u:Usage) ON (u.reportedAt);
CREATE INDEX organization_status IF NOT EXISTS FOR (o:Organization) ON (o.status);
