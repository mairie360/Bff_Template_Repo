# Bff_Template_Repo

Template of the Mairie360 Backend-for-Frontend (BFF) repositories: a Rust service (actix-web) built on the shared
crate `mairie360_bffs_lib`, with the skeleton of `Mairie360_BFF`, its OpenAPI contract, an example route that calls
Core API on behalf of the caller, and the newman, ZAP and k6 test stacks with the OpenAPI coverage gates.

## Layout

- `src/main.rs`: loads `.env`, starts the JSON logs, refuses to start without its configuration
  (`src/startup.rs`) and listens on `PORT` (4000). On SIGTERM actix stops accepting and drains the requests in flight
  for at most 10 s.
- `src/app.rs`: the app and its middlewares, outermost first: request log and `X-Request-Id`, Helmet's security
  headers (plus `default-src 'none'` outside `/docs`), the error envelope of the framework errors (405 becomes the JSON
  404), a trailing slash ignored, JSON bodies read like `express.json()` (`src/body.rs`, 100 kB). Unknown routes get
  the JSON 404.
- `src/openapi.rs`: `contracts/openapi.json` is the **source** of the contract. It is served as is at
  `/openapi.json` and `/swagger.json`, Swagger UI at `/docs`, and printed by `cargo open_api`, which the CI publishes
  as `@mairie360/<bff>-openapi`. Edit it with every route change: the tests check that the code serves it.
- `src/routes/`: `GET /health`, `GET /check_apis` (upstream reachability) and `GET /example/profile`, which forwards
  the caller's session to Core API and exposes only the fields of its contract.
- `tests/`: `app.rs` (skeleton), `example.rs` (the route against a wiremock Core API), `contract_routes.rs` (every
  operation of the contract is routed), `integration_collection.rs` (guard of the newman collection),
  `support/mod.rs` (sessions signed like Core, environment, `assert_contract` validating an answer against its
  contract schema).

## Configuration

Every upstream service is configured by `<SERVICE>_URL` (scheme optional, `http` by default) and optionally
`<SERVICE>_PORT` (used when the URL has no port), read on every call by the lib: no `localhost` default. List every
upstream in `UPSTREAM_SERVICES` (`src/startup.rs`, the BFF refuses to start without them) and probe it in
`src/routes/check_apis.rs`. `JWT_PUBLIC_KEY` holds Core's Ed25519 public key (PEM, several blocks during a rotation):
the session tokens are verified with it (EdDSA, `kid`, issuer, audience, expiry, positive `sub`), HS256 is refused.
`LOG_FORMAT` (`json` / `text`) and `LOG_LEVEL` drive the logs. `.env.example` lists them.

## Commands

```bash
cargo run                   # dev server (port 4000)
cargo test                  # unit and wiremock tests
cargo lint_check            # rustfmt check
cargo clippy -- -D warnings
cargo cov_test              # tests + 60 % line coverage gate (CI `cargo cov`)
cargo open_api              # prints the served contract
docker compose up --build   # the BFF alone, against a Core API on the host
```

## CI

`.github/workflows/cicd.yml` calls the `APIs_cicd.yml` workflow of `mairie360/CICD`, the pipeline of the Rust APIs:
cargo audit (ignores in `.cargo/audit.toml`), clippy, Semgrep and Gitleaks, `cargo open_api`, the tests with the 60 %
coverage gate, the GDPR contract check, then on `main` the `dev-<sha>` image and the contract package. The integration,
ZAP and k6 stacks gate the promotion to staging.

## Integration test stack (newman)

The cargo tests mock Core API (wiremock); `integration_test.sh` is the only test of the BFF on a real stack. It brings up
`docker-compose-integration.yml` (the upstream services of the ZAP / k6 stacks: published Core API image,
database + liquibase + `init-test.sql`, Redis) and a `newman` service that replays
`tests/postman/collection.json` with `tests/postman/environment.json` against the BFF, `--bail` on the
first failing request; the exit code of newman is the exit code of the script. Like the other stacks it
tests the image named by `IMAGE_REF` (`bff-template:local` built from `development.Dockerfile` when
empty), sources `stack_secrets.sh` (fresh Ed25519 key pair per run: Core signs, the BFF holds the public key
only) and drops the volumes before and after. In CI it is the `integration_tests` staging gate of
`promote-staging.yml` (mairie360/CICD `integration/bffs`) on the published `dev-<sha>` image: a failure
blocks the promotion; the junit report (`newman-reports/newman.xml`, gitignored) is published as job
summary and artifact.

The collection is split in two kinds of checks, both on the BFF's own routes:

- **working checks** (folders `Service`, `Session resolution`): the BFF starts, `/health`, `/check_apis`
  with every upstream `Connected`, `/openapi.json`, a JSON 404, the session is resolved against Core API
  (401 without a Bearer, the seeded Admin `sub=1` and agent `sub=2` through `/example/profile`, only the
  contract fields in the answer, `Cache-Control: no-store`);
- **business journeys** the fronts rely on: none in the template. A generated BFF replaces
  `/example/profile` with its bootstrap route and adds one folder per journey: each journey creates its
  own data (unique names with `{{run_id}}`), reads it back through the BFF, updates it, checks what the
  fronts rely on and deletes it at the end, so the collection stays replayable; it adds the refusals only
  a real upstream shows (403 of a plain user on an admin route, 404 after deletion, 409 on a duplicate).

The seeded accounts have no known password and the Postman sandbox cannot sign EdDSA: `integration_test.sh` signs
their JWTs with the run's key like Core and the compose file injects them (`jwt_admin`, `jwt_agent`, and
`jwt_forged`, Core's `kid` with another key); the pre-request script only forges `jwt_hs256`, an HS256 Admin token.
Both are refused in `Session resolution`; the committed `environment.json` holds no secret or token (`baseUrl` is the
host port, the compose file overrides it with `--env-var`). Isolated endpoint checks (validation errors,
token refusals) stay in the cargo tests: the collection only holds journeys and the checks that need a real upstream.

`tests/integration_collection.rs` guards the collection with the unit tests: every operation of
`contracts/openapi.json` has at least one request (a new route needs its request), every request has a
`pm.test`, every request targets a declared route (or `/openapi.json` / the 404 check), and the
environment commits no secret (list there the keys of the environment that must stay empty). Edit the
JSON directly (Postman v2.1), keeping one folder per journey and English names.

### Non-regression tests of a bug fix

Every bug fix ships three tests that fail on the old code and pass on the fix, named after the ticket or the bug:
a **technical unit test** (cargo: the wiremock test of the route or the unit test of the helper), a **technical
integration test** (a request of `tests/postman/collection.json` that reproduces the bug on the real stack and pins
the status, the error envelope and the answer's fields) and a **business integration test** (the journey of the
collection that the bug broke, extended so that it replays the user flow end to end). Run `./integration_test.sh`
before opening the PR; skip one of the three only when that layer cannot observe the bug, and say why in the PR.

## Security test stack (OWASP ZAP)

`./security_test.sh` starts the isolated stack of
`docker-compose-security.yml`: database + migrations, `init-test.sql` seed, Redis, Core API,
BFF User and this BFF, then `zap-api-scan.py` replays every operation of `/openapi.json` with a
the admin JWT of the run (`sub=1`, EdDSA, signed by `stack_secrets.sh` like Core signs it) and fails on any
WARN/FAIL alert not neutralized in `.zap/rules.tsv`. `security_test.sh` and `performance_test.sh` source `stack_secrets.sh`: a fresh
Ed25519 key pair per run, Core gets the pair, the BFFs only the public key, no `JWT_SECRET` anywhere and nothing committed.

The stack never builds the BFF: it runs the image named by `IMAGE_REF`. In CI, that is the
`dev-<sha>` image `release-dev` has just published, the same artifact that is then promoted to
staging and prod. When `IMAGE_REF` is empty (local use), `security_test.sh` first builds
`bff-template:local` from `development.Dockerfile` (the scripts still pass `./.npmrc` as a build secret, unused by
the Rust build).

The stack also runs the OpenAPI coverage hook of `mairie360/CICD` (`tests/zap/zap_hooks.py`),
checked out as `cicd-repo/` by the CI jobs and cloned there by `security_test.sh` at the release
tag commented next to the `cicd_version` SHA in `.github/workflows/cicd.yml` (`CICD_VERSION` overrides it). After the
scan, it fails when an operation of the spec was never reached, or when an operation that requires
`bearerAuth` only got 401/403. The contract requires `bearerAuth` at the top level;
public operations (`/health`, `/check_apis`) declare `security: []`, so a new route is authenticated by default.

### Test modules

`security_test.sh` and `performance_test.sh` run one pass per test module, each on a fresh stack. The modules are
listed once, in `TEST_MODULE_NAMES` of `scripts/module-selection.sh`: the template has one, `bff`, whose pass runs the
whole contract (one scan, one load test). `TEST_MODULES` picks them (a comma or space list, or `all`; empty: every
module), and `scripts/test-modules.sh zap|k6` prints them one per line: the staging promotion of `mairie360/CICD` runs
one ZAP and one k6 job per printed module, in parallel, with `TEST_MODULES=<module>` (MAIR-1406). A BFF that grows
modules lists them there and gives each pass its own cut of the contract, as `Mairie360_BFF` does
(`scripts/test-modules.mjs`), so that the union of the passes still covers every operation.

## Performance test stack (k6)

`./performance_test.sh` starts the same isolated stack from `docker-compose-performance.yml`, with
k6 (`load-test.js`) in place of ZAP. It tests the image named by `IMAGE_REF` like the security stack
and clones `mairie360/CICD` into `cicd-repo/` the same way. `load-test.js` holds one handler per
operation of `contracts/openapi.json` through the shared `tests/k6/coverage.js`: k6 aborts at init
when an operation has no handler, and fails its `operations_uncovered` threshold when a handler does
not send its request. **Adding a route means adding its handler in `load-test.js`.** Two scenarios
run: `crud` (2 VUs) calls every handler once per iteration, writes included, and carries the gate;
`reads` (ramp to 20 VUs) replays only the GET handlers. Every operation has a `p(95)` threshold by
family (50 ms for `/health`, 150 ms for `/check_apis`, 400 ms for reads, 800 ms for writes), with
`http_req_failed < 1%` and `checks > 99%`.

`contracts/openapi.json` is the reference of both gates: edit it with every route or schema change.

## Shared building blocks (`mairie360_bffs_lib`)

A BFF uses the lib instead of its own copy:

- errors: return `HttpResult<HttpResponse>` and fail with `HttpError`; every error answers
  `{ error: { code, message, details } }`, never an upstream body or the message of an unexpected error;
- session: wrap a session-bound scope with `from_fn(require_session)` then `from_fn(no_store)` (401 before any
  upstream call, `Cache-Control: no-store`); read it with the `Session` extractor;
- upstream calls: `as_caller("<SERVICE>", req.headers())` then `call_upstream("<SERVICE>", CallOptions::declared(&[..]),
  || ...)`: declared 4xx relayed with a generic message, 429 with `Retry-After`, no answer or an unusable body 502,
  `with_retry()` for idempotent calls only;
- validation: `validation_error(RequestLocation::Body, &issues)` answers 400 `Validation failed` naming every
  `body.<field>`; `TextField` holds the APIs' text rules;
- `check_apis`, `RateLimiter`, `MemoryCache`, `map_with_concurrency`, the Paris date helpers and the roles.

## Creating a BFF from this template

1. Rename `bff-template` / `bff_template` (lines marked `#change bff name`, `Cargo.toml`, the compose files, the
   workflow's `package_name`) and pick the port.
2. Replace `src/routes/example.rs` with the routes of the BFF, and its operations in `contracts/openapi.json`.
3. List the upstreams in `src/startup.rs`, `src/routes/check_apis.rs` (and `CheckApisResponse`), the compose stacks and
   `.env.example`.
4. Replace `tests/example.rs`, the newman folders, the k6 handlers of `load-test.js` and `init-test.sql` with the BFF's.
