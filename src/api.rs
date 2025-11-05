// src/api.rs
// This file is the public-facing module for all external API interactions.

// Make the banking submodule public.
pub mod banking;

// Re-export the primary client struct so other modules can use it via `crate::api::*`.
pub use banking::BankingClients;
