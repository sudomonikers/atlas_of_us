// =============================================================================
// Atlas of Us — Migration 029: the social graph
//
// The people in a person's life (documentation/data_model/social/social.md).
// Everyone is a Person, matched on the Handles they're reached at: an email, a
// phone or a LinkedIn profile. This adds the constraints and the indexes the
// links are read on, and gives every account Handles for its email and phone, so
// someone importing their contacts finds the people already on the Atlas. Run it
// before deploying the atlas-api and atlas-jobs that import contacts.
//
// Idempotent: safe to re-run.
// =============================================================================

CREATE CONSTRAINT handle_key IF NOT EXISTS FOR (h:Handle) REQUIRE h.key IS UNIQUE;
CREATE CONSTRAINT organization_id IF NOT EXISTS FOR (o:Organization) REQUIRE o.id IS UNIQUE;
CREATE CONSTRAINT organization_key IF NOT EXISTS FOR (o:Organization) REQUIRE o.key IS UNIQUE;

CREATE INDEX friend_of_id IF NOT EXISTS FOR ()-[r:FRIEND_OF]-() ON (r.id);
CREATE INDEX friend_of_by IF NOT EXISTS FOR ()-[r:FRIEND_OF]-() ON (r.by);
CREATE INDEX family_of_id IF NOT EXISTS FOR ()-[r:FAMILY_OF]-() ON (r.id);
CREATE INDEX family_of_by IF NOT EXISTS FOR ()-[r:FAMILY_OF]-() ON (r.by);
CREATE INDEX works_with_id IF NOT EXISTS FOR ()-[r:WORKS_WITH]-() ON (r.id);
CREATE INDEX works_with_by IF NOT EXISTS FOR ()-[r:WORKS_WITH]-() ON (r.by);
CREATE INDEX worked_at_id IF NOT EXISTS FOR ()-[r:WORKED_AT]-() ON (r.id);
CREATE INDEX worked_at_by IF NOT EXISTS FOR ()-[r:WORKED_AT]-() ON (r.by);

// every account is reached at its email and phone. Phones are stored in +E.164 already
MATCH (p:Person) WHERE p.email IS NOT NULL
MERGE (h:Handle {key: 'email:' + toLower(trim(p.email))}) ON CREATE SET h.kind = 'email'
MERGE (p)-[:REACHED_AT]->(h);

MATCH (p:Person) WHERE p.phone IS NOT NULL
MERGE (h:Handle {key: 'phone:' + p.phone}) ON CREATE SET h.kind = 'phone'
MERGE (p)-[:REACHED_AT]->(h);
