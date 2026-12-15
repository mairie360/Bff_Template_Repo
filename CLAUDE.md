# CLAUDE.md

Guidance for Claude Code in this repository. Read `../CLAUDE.md` and `README.md` first.

Template of the Mairie360 BFFs: a Rust service (actix-web, `mairie360_bffs_lib`) with the skeleton of
`Mairie360_BFF`. Keep it in step with that BFF: a fix to the shared skeleton (`src/app.rs`, `src/body.rs`,
`src/openapi.rs`, `src/startup.rs`, `tests/support/mod.rs`, the Dockerfiles, the CI) lands in both.

- `contracts/openapi.json` is the source of the contract (served as is, printed by `cargo open_api`); edit it with
  every route change. `tests/contract_routes.rs` checks every operation is routed, `assert_contract` that answers
  match its schemas, `tests/integration_collection.rs` that the newman collection covers every operation.
- Gates: `cargo lint_check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo cov_test` (60 %).
- Test stacks: `./integration_test.sh` (newman), `./security_test.sh` (ZAP), `./performance_test.sh` (k6), see
  `README.md`. ZAP and k6 run one pass per module of `scripts/module-selection.sh` (`bff` only here; `TEST_MODULES`
  picks them) and `scripts/test-modules.sh zap|k6` lists them for the promotion's matrix (MAIR-1406);
  `tests/test_modules_script.rs` keeps the two in step.

## Shutdown

actix-web handles SIGTERM itself (also as PID 1): it stops accepting, drains the requests in flight for at most 10 s
(`SHUTDOWN_TIMEOUT_SECS` of the lib) and exits. The pod's `preStop` (5 s) and grace period (30 s) live in
`Devops/Deploiment`.
