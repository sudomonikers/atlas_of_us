//The ways into the domains: the HTTP routes the sites call, put together by part (http.rs), and the MCP server people's
//agents call (mcp.rs). Neither owns data; each calls the domains' handlers
pub mod http;
pub mod mcp;
