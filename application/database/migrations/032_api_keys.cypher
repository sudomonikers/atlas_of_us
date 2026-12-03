// =============================================================================
// Atlas of Us — Migration 032: API keys
//
// People make API keys for their own agents, which call the MCP server at /mcp
// (documentation/architecture/mcp.md). An ApiKey hangs off its Person by
// HAS_API_KEY and holds a SHA-256 hash of the key, which is how the api finds
// the key a call presents. Run it before deploying the atlas-api with /mcp.
//
// Idempotent: safe to re-run.
// =============================================================================

CREATE CONSTRAINT api_key_hash IF NOT EXISTS FOR (k:ApiKey) REQUIRE k.hash IS UNIQUE;
CREATE CONSTRAINT api_key_id IF NOT EXISTS FOR (k:ApiKey) REQUIRE k.id IS UNIQUE;
