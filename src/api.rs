// src/api.rs

pub mod client;
pub mod models;
pub mod consents;
pub mod accounts;
pub mod transactions;

pub use client::{Bank, BankClient, BankingClients, BankingError};
pub use models::{ApiResponse, AccountData, TransactionData, ConsentResponse};
