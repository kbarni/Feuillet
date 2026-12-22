//! Feuillet for shells, scripts and AI agents (design §2.6): the same read-only view of a library as
//! commands ([`library`], used by `main.rs`) and as an MCP server over stdio ([`mcp`]). Nothing here opens
//! a port or makes a network request.

pub mod library;
pub mod mcp;
