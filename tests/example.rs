//! `GET /example/profile` against a mocked Core API: the caller's session is forwarded, only the contract's fields are
//! exposed, and every failure of Core becomes the answer the contract declares.

mod support;

use actix_web::http::header;
use actix_web::test::{call_service, init_service, TestRequest};
use bff_template::app;
use serial_test::serial;
use support::{assert_contract, bearer, json_of, token, with_env};
use wiremock::matchers::{header as has_header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const ME: &str = "/api/v1/user/me/";

fn core_me() -> serde_json::Value {
    serde_json::json!({
        "id": 2, "first_name": "Anne", "last_name": "Le Gall", "email": "anne.le-gall@mairie360.fr",
        "role": "user", "groups": [1], "status": "active", "phone_number": "0600000000"
    })
}

async fn get_profile(authorization: Option<&str>) -> (u16, serde_json::Value, Option<String>) {
    let service = init_service(app()).await;
    let mut request = TestRequest::get().uri("/example/profile");
    if let Some(authorization) = authorization {
        request = request.insert_header((header::AUTHORIZATION, authorization));
    }
    let response = call_service(&service, request.to_request()).await;
    let cache = response
        .headers()
        .get(header::CACHE_CONTROL)
        .map(|value| value.to_str().unwrap().to_owned());
    let (status, body) = json_of(response).await;
    (status, body, cache)
}

#[actix_web::test]
#[serial]
async fn forwards_the_caller_session_and_only_exposes_the_profile_fields() {
    let core = MockServer::start().await;
    let authorization = bearer(2, "user");
    Mock::given(method("GET"))
        .and(path(ME))
        .and(has_header("authorization", authorization.as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(core_me()))
        .expect(1)
        .mount(&core)
        .await;
    with_env(Some(&core.uri()), async {
        let (status, body, cache) = get_profile(Some(&authorization)).await;
        assert_eq!(status, 200);
        assert_eq!(body, serde_json::json!({"first_name": "Anne", "last_name": "Le Gall", "email": "anne.le-gall@mairie360.fr"}));
        assert_eq!(cache.as_deref(), Some("no-store"));
        assert_contract("GET", "/example/profile", status, &body);
    })
    .await;
}

#[actix_web::test]
#[serial]
async fn forwards_the_session_normalised_to_bearer() {
    let core = MockServer::start().await;
    let raw = token(2, "user");
    Mock::given(method("GET"))
        .and(path(ME))
        .and(has_header(
            "authorization",
            format!("Bearer {raw}").as_str(),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(core_me()))
        .expect(1)
        .mount(&core)
        .await;
    with_env(Some(&core.uri()), async {
        let (status, _, _) = get_profile(Some(&format!("bearer   {raw}"))).await;
        assert_eq!(status, 200);
    })
    .await;
}

#[actix_web::test]
#[serial]
async fn relays_the_declared_core_statuses_with_a_generic_message() {
    for status in [401_u16, 404] {
        let core = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(ME))
            .respond_with(
                ResponseTemplate::new(status)
                    .set_body_json(serde_json::json!({"error": "secret detail"})),
            )
            .mount(&core)
            .await;
        with_env(Some(&core.uri()), async {
            let (answered, body, _) = get_profile(Some(&bearer(2, "user"))).await;
            assert_eq!(answered, status);
            assert!(!body.to_string().contains("secret detail"));
            assert_contract("GET", "/example/profile", answered, &body);
        })
        .await;
    }
}

#[actix_web::test]
#[serial]
async fn turns_a_core_500_into_a_502_without_relaying_its_body_nor_retrying() {
    let core = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(ME))
        .respond_with(ResponseTemplate::new(500).set_body_string("stack trace with secrets"))
        .expect(1)
        .mount(&core)
        .await;
    with_env(Some(&core.uri()), async {
        let (status, body, _) = get_profile(Some(&bearer(2, "user"))).await;
        assert_eq!(
            (status, &body["error"]["code"]),
            (502, &"BAD_GATEWAY".into())
        );
        assert!(!body.to_string().contains("secrets"));
        assert_contract("GET", "/example/profile", status, &body);
    })
    .await;
}

#[actix_web::test]
#[serial]
async fn retries_the_idempotent_get_once_after_a_transient_core_503() {
    let core = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(ME))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .mount(&core)
        .await;
    Mock::given(method("GET"))
        .and(path(ME))
        .respond_with(ResponseTemplate::new(200).set_body_json(core_me()))
        .mount(&core)
        .await;
    with_env(Some(&core.uri()), async {
        let (status, _, _) = get_profile(Some(&bearer(2, "user"))).await;
        assert_eq!(status, 200);
    })
    .await;
    assert_eq!(core.received_requests().await.unwrap().len(), 2);
}

#[actix_web::test]
#[serial]
async fn answers_502_when_core_answers_without_the_profile_fields_or_is_unreachable() {
    let core = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(ME))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 2})))
        .mount(&core)
        .await;
    with_env(Some(&core.uri()), async {
        let (status, _, _) = get_profile(Some(&bearer(2, "user"))).await;
        assert_eq!(status, 502);
    })
    .await;
    with_env(Some("http://127.0.0.1:9"), async {
        let (status, body, _) = get_profile(Some(&bearer(2, "user"))).await;
        assert_eq!(status, 502);
        assert_contract("GET", "/example/profile", status, &body);
    })
    .await;
}

#[actix_web::test]
#[serial]
async fn checks_the_session_before_the_configuration() {
    with_env(None, async {
        let (status, body, cache) = get_profile(None).await;
        assert_eq!(
            (status, &body["error"]["code"]),
            (401, &"UNAUTHORIZED".into())
        );
        assert_eq!(cache.as_deref(), Some("no-store"));
        assert_contract("GET", "/example/profile", status, &body);
        let (status, body, _) = get_profile(Some(&bearer(2, "user"))).await;
        assert_eq!(status, 503);
        assert_contract("GET", "/example/profile", status, &body);
    })
    .await;
}

#[actix_web::test]
#[serial]
async fn refuses_forged_expired_and_foreign_tokens_without_calling_core() {
    let core = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(core_me()))
        .expect(0)
        .mount(&core)
        .await;
    let other = ed25519_dalek::SigningKey::from_bytes(&[9u8; 32]);
    let forged = support::sign(
        &other,
        &serde_json::json!({"alg": "EdDSA", "typ": "JWT", "kid": mairie360_bffs_lib::session::thumbprint(&support::signing_key().verifying_key())}),
        &serde_json::json!({"sub": "2", "exp": 4_000_000_000_i64, "iss": "mairie360-core", "aud": "mairie360"}),
    );
    let expired = support::sign(
        &support::signing_key(),
        &serde_json::json!({"alg": "EdDSA", "typ": "JWT", "kid": mairie360_bffs_lib::session::thumbprint(&support::signing_key().verifying_key())}),
        &serde_json::json!({"sub": "2", "exp": 1, "iss": "mairie360-core", "aud": "mairie360"}),
    );
    with_env(Some(&core.uri()), async {
        for authorization in [
            format!("Bearer {forged}"),
            format!("Bearer {expired}"),
            "Basic abc".to_owned(),
            "Bearer garbage".to_owned(),
        ] {
            let (status, _, _) = get_profile(Some(&authorization)).await;
            assert_eq!(status, 401, "{authorization}");
        }
    })
    .await;
}
