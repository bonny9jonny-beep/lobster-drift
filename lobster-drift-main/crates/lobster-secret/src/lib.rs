//! Lobster Drift's keyring: the storage format (`store`) and, later, the Secret Service daemon
//! `lobster-secretd` that serves it.

pub mod client;
pub mod daemon;
pub mod dh;
pub mod secmem;
pub mod setup;
pub mod store;
