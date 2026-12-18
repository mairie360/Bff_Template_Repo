//! Template of the Mairie360 Backends-for-Frontends (actix-web): copy it to start a BFF, then replace the example
//! route with the routes of the BFF.

pub mod app;
pub mod body;
pub mod features;
pub mod openapi;
pub mod routes;
pub mod startup;

pub use app::{app, app_with};
