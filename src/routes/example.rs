//! Example of an authenticated route: it forwards the caller's session to Core API and only exposes the fields its own
//! contract declares. Replace it with the routes of the BFF (and update `load-test.js`, `init-test.sql`, the newman
//! collection and the tests accordingly).
//!
//! The scope is behind `no_store` and `require_session`: a request without an `Authorization: Bearer <token>` Core
//! signed gets a 401 before any upstream call. Validate request input with the lib too: `validation_error` answers a
//! 400 `Validation failed` listing every `body.<field>` in error.

use actix_web::middleware::from_fn;
use actix_web::{web, HttpRequest, HttpResponse};
use mairie360_bffs_lib::auth::no_store;
use mairie360_bffs_lib::session::require_session;
use mairie360_bffs_lib::upstream::{as_caller, call_upstream, CallOptions};
use mairie360_bffs_lib::HttpResult;
use serde::{Deserialize, Serialize};

/// `Profile` of the contract. Deserializing Core's answer into it drops the fields the contract does not expose
/// (groups, role, status, phone); a missing field makes the answer unusable: 502.
#[derive(Debug, Serialize, Deserialize)]
pub struct Profile {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
}

/// Core API statuses this route relays as is: every other upstream status becomes a 502.
const RELAYED: [u16; 2] = [401, 404];

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/example")
            .wrap(from_fn(require_session))
            .wrap(from_fn(no_store))
            .route("/profile", web::get().to(profile)),
    );
}

/// `GET /example/profile`: Core API `GET /api/v1/user/me/` on behalf of the caller. `with_retry` (one retry on no
/// answer / 502 / 503 / 504) is for idempotent calls only, never for a POST.
async fn profile(req: HttpRequest) -> HttpResult<HttpResponse> {
    let core = as_caller("CORE_API", req.headers())?;
    let profile: Profile = call_upstream(
        "CORE_API",
        CallOptions::declared(&RELAYED).with_retry(),
        || core.get("/api/v1/user/me/").send_json(),
    )
    .await?;
    Ok(HttpResponse::Ok().json(profile))
}
