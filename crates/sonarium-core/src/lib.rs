//! Shared, Tauri-free Rust core for Sonarium.
//!
//! Both the Android shell and the gpui desktop shell depend on this crate for
//! SQLite history, encrypted backups, network policy, the loopback stream
//! proxy and the `sonarium-api` client. Platform shells keep only their own
//! command/RPC glue.

pub mod adblock;
pub mod api;
pub mod backup;
pub mod db;
pub mod history;
pub mod net;
pub mod offline;
pub mod stream_server;
