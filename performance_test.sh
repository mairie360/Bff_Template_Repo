#!/usr/bin/env bash
# Runs the isolated k6 performance stack, prints the results and tears the stack down.

COMPOSE_FILE="docker-compose-performance.yml"
SERVICE_NAME="k6-perf-test"

# The test modules of this BFF (scripts/module-selection.sh, MAIR-1406): one by default, `bff`, whose pass runs the
# whole contract. TEST_MODULES (comma or space list, or `all`; empty: every module) picks them: the staging promotion
# runs one job per module listed by scripts/test-modules.sh. Each pass brings up a fresh stack of its own.
# shellcheck source=scripts/module-selection.sh
source ./scripts/module-selection.sh || exit 1
TEST_KIND=k6 select_test_modules || exit 1

# The CI exports IMAGE_REF (the image published by release-dev). Locally, build
# the BFF under test from development.Dockerfile and point the stack at it.
if [ -z "${IMAGE_REF:-}" ]; then
  LOCAL_IMAGE="bff-template:local" #change bff name
  echo "==> [0/4] Building $LOCAL_IMAGE from development.Dockerfile..."
  docker build -f development.Dockerfile -t "$LOCAL_IMAGE" \
    --secret id=npmrc,src=.npmrc \
    --secret id=node_auth_token,env=NODE_AUTH_TOKEN \
    . || exit 1
  export IMAGE_REF="$LOCAL_IMAGE"
fi
echo "==> BFF under test: $IMAGE_REF"

# Shared CI test files (OpenAPI coverage gate: ZAP hook and k6 coverage module). CI checks
# mairie360/CICD out as cicd-repo/; locally it is cloned once at the cicd_version pinned in
# .github/workflows/cicd.yml (override with CICD_VERSION, e.g. a branch not released yet).
CICD_DIR="cicd-repo"
if [ ! -f "$CICD_DIR/tests/k6/coverage.js" ]; then
  CICD_VERSION="${CICD_VERSION:-$(sed -n -e 's/^[[:space:]]*cicd_version:.*#[[:space:]]*\(v[0-9][0-9.]*\).*/\1/p' -e t -e 's/^[[:space:]]*cicd_version:[[:space:]]*\([^[:space:]#]*\).*/\1/p' .github/workflows/cicd.yml | head -n 1)}"
  echo "==> Fetching mairie360/CICD $CICD_VERSION into $CICD_DIR/..."
  rm -rf "$CICD_DIR"
  git clone --quiet --depth 1 --branch "$CICD_VERSION" https://github.com/mairie360/CICD "$CICD_DIR" || exit 1
fi

# Fresh Ed25519 key pair for this run (MAIR-680): Core signs the session JWTs with it, the BFFs only
# get the public key, and the runner's token is signed like Core signs it. Nothing is committed.
# shellcheck source=stack_secrets.sh
source ./stack_secrets.sh || exit 1
# The load test runs as the seeded user (sub=2, role user).
USER_JWT="$(sign_jwt 2 user 14400)" || exit 1
export USER_JWT

EXIT_CODE=0
FAILED=""
for module in $MODULES; do
  echo "==> [$module 1/4] Starting the stack and the k6 test..."
  # Fresh volumes on every pass: a volume left by a previous run or pass would hand the stack its
  # rows instead of the seed under test.
  if ! docker compose -f "$COMPOSE_FILE" down -v --remove-orphans > /dev/null 2>&1; then
    echo "==> Could not remove the previous stack and its volumes: its rows would reach this run."
    exit 1
  fi
  # A failed dependency (seeder, migration, upstream readiness) leaves the test container created but
  # never started, and `docker compose wait` then reports its exit code as 0: fail here instead.
  if ! docker compose -f "$COMPOSE_FILE" up -d; then
    echo "==> The stack did not start: a dependency failed. Logs:"
    docker compose -f "$COMPOSE_FILE" logs --tail 80
    docker compose -f "$COMPOSE_FILE" down -v
    exit 1
  fi

  echo "==> [$module 2/4] Waiting for the k6 test to finish..."
  docker compose -f "$COMPOSE_FILE" wait "$SERVICE_NAME"
  MODULE_CODE=$?

  echo "==> [$module 3/4] k6 results (logs)..."
  docker compose -f "$COMPOSE_FILE" logs "$SERVICE_NAME"

  echo "==> [$module 4/4] Removing the containers..."
  docker compose -f "$COMPOSE_FILE" down -v

  echo "==> Module $module: exit code $MODULE_CODE"
  if [ "$MODULE_CODE" -ne 0 ]; then
    EXIT_CODE=$MODULE_CODE
    FAILED="$FAILED $module"
  fi
done
[ -n "$FAILED" ] && echo "==> Modules whose test failed:$FAILED"

echo "----------------------------------------"
echo "Final exit code: $EXIT_CODE"
echo "----------------------------------------"

exit $EXIT_CODE
