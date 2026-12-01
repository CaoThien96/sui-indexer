//! Selective Sui indexer library: allowlist, store shape, and query-events RPC surface.
//! Feature code is filled in by BUILD from intent/replace-graphql-events/{spec,plan}.md.

pub mod allowlist;
pub mod ingest;
pub mod rpc;
pub mod store;

pub use allowlist::EventAllowlist;
pub use store::{EventCursor, StoredEvent};
