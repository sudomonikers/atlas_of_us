// =============================================================================
// Atlas of Us — Migration 034: the graph in three parts
//
// Every node carries one of three labels beside its own
// (documentation/architecture/ADRs/hub_and_spokes.md):
//
//   Atlas       the model of what any person can be, and the world they live in
//   Profile     what is known about one person
//   Instrument  how the Atlas measures people
//
// This gives every existing node its part, copies the emails, phones and
// LinkedIn address imported for each person without an account from their
// PersonConfig onto their Person, and removes the Thought nodes nothing reads.
// It only adds, so run it before deploying the code that reads the parts and
// the contact details on Person. 036_operational_records_cleanup.cypher removes
// what this leaves behind, after the deploy.
//
// Idempotent: safe to re-run.
// =============================================================================

// -----------------------------------------------------------------------------
// Atlas
// -----------------------------------------------------------------------------

MATCH (n:Topic) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:Idea) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:BloomLevel) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:Skill) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:DreyfusLevel) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:Ability) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:BodyFunction) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:BodyPart) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:Condition) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:Characteristic) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:PersonalityDomain) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:PersonalityTrait) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:Occupation) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:WorkDemand) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:Organization) WHERE NOT n:Atlas CALL (n) { SET n:Atlas } IN TRANSACTIONS OF 5000 ROWS;

// -----------------------------------------------------------------------------
// Profile
// -----------------------------------------------------------------------------

MATCH (n:Person) WHERE NOT n:Profile CALL (n) { SET n:Profile } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:Evidence) WHERE NOT n:Profile CALL (n) { SET n:Profile } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:Achievement) WHERE NOT n:Profile CALL (n) { SET n:Profile } IN TRANSACTIONS OF 5000 ROWS;

// -----------------------------------------------------------------------------
// Instrument
// -----------------------------------------------------------------------------

MATCH (n:PersonalityScenario) WHERE NOT n:Instrument CALL (n) { SET n:Instrument } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:PersonalityScenarioQuestion) WHERE NOT n:Instrument CALL (n) { SET n:Instrument } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:QuizQuestion) WHERE NOT n:Instrument CALL (n) { SET n:Instrument } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:Collection) WHERE NOT n:Instrument CALL (n) { SET n:Instrument } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:Measurement) WHERE NOT n:Instrument CALL (n) { SET n:Instrument } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:MeasurementNorm) WHERE NOT n:Instrument CALL (n) { SET n:Instrument } IN TRANSACTIONS OF 5000 ROWS;
MATCH (n:AbilityTip) WHERE NOT n:Instrument CALL (n) { SET n:Instrument } IN TRANSACTIONS OF 5000 ROWS;

// -----------------------------------------------------------------------------
// Contact details imported for people without an account, onto their Person
// -----------------------------------------------------------------------------

MATCH (p:Person)-[:HAS_CONFIG]->(c:PersonConfig)
WHERE p.username IS NULL AND (c.emails IS NOT NULL OR c.phones IS NOT NULL OR c.linkedin IS NOT NULL)
CALL (p, c) { SET p.emails = c.emails, p.phones = c.phones, p.linkedin = c.linkedin } IN TRANSACTIONS OF 1000 ROWS;

// -----------------------------------------------------------------------------
// Thought nodes, which nothing reads or writes
// -----------------------------------------------------------------------------

MATCH (n:Thought) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 1000 ROWS;
