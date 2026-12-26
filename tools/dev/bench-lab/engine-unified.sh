#!/bin/bash
# Records Core's engine argv for the equivalence diff, then uses the E2E launcher unchanged.
set -euo pipefail
(( $# == 1 )) || printf '%q ' "$@" >"$E2E_LOGS/engine-argv.txt"
exec /harness/engine.sh "$@"
