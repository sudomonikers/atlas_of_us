// =============================================================================
// Atlas of Us — Migration 030: phone codes
//
// A person signs up with a one-time code texted to their phone, kept on a
// PhoneCode for that number until their account is made. This makes each number's
// PhoneCode unique, which also indexes the lookup. Run it before deploying the
// atlas-api that sends codes.
//
// Idempotent: safe to re-run.
// =============================================================================

CREATE CONSTRAINT phone_code_phone IF NOT EXISTS FOR (c:PhoneCode) REQUIRE c.phone IS UNIQUE;
