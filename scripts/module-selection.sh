#!/usr/bin/env bash
# Sourced by security_test.sh, performance_test.sh and scripts/test-modules.sh (MAIR-1406): the one place that says
# which test modules this BFF has and which ones a run tests. The template has a single module, `bff`, whose pass runs
# the whole contract on a fresh stack: today's single ZAP scan and single k6 run. A BFF that grows modules lists them
# in TEST_MODULE_NAMES and cuts the contract per module (see Mairie360_BFF, scripts/test-modules.mjs), so that the
# staging promotion of mairie360/CICD runs one job per module.
#
#   TEST_KIND      `zap` or `k6`, set by the calling script.
#   TEST_MODULES   comma or space separated list of modules, or `all`. Empty: every module (`all`).
#
# select_test_modules sets ALL_MODULES and MODULES (space separated) and returns 1 on an unknown test kind or module.
# It writes no file and prints its diagnostics on stderr.

# Every test module of this BFF, in the order the scripts run them. Names: [a-z0-9-]+, never `all`.
TEST_MODULE_NAMES="bff" #change bff modules

select_test_modules() {
  case "${TEST_KIND:-}" in
    zap | k6) ;;
    *) echo "TEST_KIND must be zap or k6, not '${TEST_KIND:-}'" >&2; return 1 ;;
  esac
  ALL_MODULES="$TEST_MODULE_NAMES"
  # Split with `read`, which takes quotes literally: a malformed value stays an unknown module instead of an empty
  # one that would select everything. `read -d ''` returns 1 at the end of the input.
  local requested
  local -a names=()
  local TEST_MODULES_LIST="${TEST_MODULES:-}"
  read -r -d '' -a names <<< "${TEST_MODULES_LIST//,/ }" || true
  requested="${names[*]}"
  if [ -z "$requested" ] || [ "$requested" = "all" ]; then
    MODULES="$ALL_MODULES"
  else
    MODULES="$requested"
  fi
  local module
  for module in $MODULES; do
    case " $ALL_MODULES " in
      *" $module "*) ;;
      *) echo "Unknown module '$module': $ALL_MODULES" >&2; return 1 ;;
    esac
  done
  echo "==> Modules to test ($TEST_KIND): $MODULES" >&2
}
