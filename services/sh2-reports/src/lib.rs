//! `sh2-reports` centralized E2E-encrypted bug & crash report ingestion server (`SH2-313`).

pub mod config;
pub mod crypto;
pub mod db;
pub mod integrations;
pub mod rate_limit;
pub mod routes;
pub mod storage;

#[cfg(test)]
mod tests;
