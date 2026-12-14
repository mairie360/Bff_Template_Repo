#!/usr/bin/env bash
# MAIR-1406: lists, one per line, the modules security_test.sh (`zap`) or performance_test.sh (`k6`) would test with
# TEST_MODULES unset (scripts/module-selection.sh). The staging promotion of mairie360/CICD runs it on the promoted
# commit and starts one job per printed module, with TEST_MODULES=<module>.
#
#   scripts/test-modules.sh zap|k6
#
# Only module names go to stdout; diagnostics go to stderr. Needs bash only, writes no file.
set -u

case "${1:-}" in
  zap | k6) ;;
  *) echo "usage: scripts/test-modules.sh zap|k6" >&2; exit 2 ;;
esac

cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 1
unset TEST_MODULES
TEST_KIND="$1"
# shellcheck source=scripts/module-selection.sh
source ./scripts/module-selection.sh || exit 1
select_test_modules || exit 1
for module in $MODULES; do
  printf '%s\n' "$module"
done
