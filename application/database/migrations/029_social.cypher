// =============================================================================
// Atlas of Us — Migration 029: the social graph
//
// The people in a person's life (documentation/data_model/social/social.md).
// This adds the constraints on Organization and the indexes the links are read
// on. Run it before deploying the atlas-api and atlas-jobs that import contacts.
//
// Idempotent: safe to re-run.
// =============================================================================

CREATE CONSTRAINT organization_id IF NOT EXISTS FOR (o:Organization) REQUIRE o.id IS UNIQUE;
CREATE CONSTRAINT organization_key IF NOT EXISTS FOR (o:Organization) REQUIRE o.key IS UNIQUE;

CREATE INDEX partner_of_id IF NOT EXISTS FOR ()-[r:PARTNER_OF]-() ON (r.id);
CREATE INDEX partner_of_by IF NOT EXISTS FOR ()-[r:PARTNER_OF]-() ON (r.by);
CREATE INDEX family_of_id IF NOT EXISTS FOR ()-[r:FAMILY_OF]-() ON (r.id);
CREATE INDEX family_of_by IF NOT EXISTS FOR ()-[r:FAMILY_OF]-() ON (r.by);
CREATE INDEX friend_of_id IF NOT EXISTS FOR ()-[r:FRIEND_OF]-() ON (r.id);
CREATE INDEX friend_of_by IF NOT EXISTS FOR ()-[r:FRIEND_OF]-() ON (r.by);
CREATE INDEX acquaintance_of_id IF NOT EXISTS FOR ()-[r:ACQUAINTANCE_OF]-() ON (r.id);
CREATE INDEX acquaintance_of_by IF NOT EXISTS FOR ()-[r:ACQUAINTANCE_OF]-() ON (r.by);
CREATE INDEX colleague_of_id IF NOT EXISTS FOR ()-[r:COLLEAGUE_OF]-() ON (r.id);
CREATE INDEX colleague_of_by IF NOT EXISTS FOR ()-[r:COLLEAGUE_OF]-() ON (r.by);
CREATE INDEX worked_at_id IF NOT EXISTS FOR ()-[r:WORKED_AT]-() ON (r.id);
CREATE INDEX worked_at_by IF NOT EXISTS FOR ()-[r:WORKED_AT]-() ON (r.by);
