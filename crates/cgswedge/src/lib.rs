//! What runs at the edge, with no I/O: the MCP endpoint over prebuilt answers ([`mcp`]),
//! the class of a visitor and the counter events ([`visitor`]). The Worker and the local
//! server both call these functions, so what is tested here is what is served.

pub mod mcp;
pub mod visitor;
