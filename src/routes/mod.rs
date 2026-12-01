//! Routes of the BFF.

pub mod check_apis;
pub mod example;
pub mod health;

use actix_web::web;

/// Mounts every route of the contract.
pub fn configure(cfg: &mut web::ServiceConfig) {
    health::configure(cfg);
    check_apis::configure(cfg);
    example::configure(cfg);
}
