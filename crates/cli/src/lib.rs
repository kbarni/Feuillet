//! Feuillet for shells, scripts and AI agents (design §2.6): reading ([`library`]) and changing
//! ([`write`]) a library's documents, as commands (`main.rs`) and as an MCP server over stdio ([`mcp`]). Nothing here opens
//! a port or makes a network request.

pub mod library;
pub mod mcp;
pub mod write;
