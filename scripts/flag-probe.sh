#!/usr/bin/env bash
# Build upstream Noir, unpatched, with its `bls12_381` cargo feature and record what compiles, what runs and what breaks.
# Usage: scripts/flag-probe.sh <lab dir> <label> <noir commit> <rust toolchain> [extra cargo flags]
#   <lab dir> holds (or receives) a blobless Noir clone and one worktree per label.
#   Each step's rc goes to <lab dir>/<label>-probe/probe.tsv and its log to <lab dir>/<label>-probe/logs/<step>.log.
#   Set ONLY to a space-separated list of step names to run just those (rows append to probe.tsv).
#   Set RLANE to a wrapper script path to run every cargo step through it as `bash $RLANE <name> -- <cmd...>`.
#   Set EXPECT to a committed table (results/flag-probe-*.tsv): the run then exits 1 unless this run's table holds
#   the same steps with the same return codes (scripts/flag-probe-check.sh). Use it on a full run; the v1.0.0 table
#   includes the two control rows, which need NARGO_CONTROL.
set -uo pipefail
lab=$1; label=$2; commit=$3; tc=$4; shift 4
extra=("$@")
src="$lab/noir"
wt="$lab/$label"
out="$lab/$label-probe"
export CARGO_TARGET_DIR="$lab/target-$label"
mkdir -p "$out/logs"

if [ ! -d "$src/.git" ]; then
  git clone --quiet --filter=blob:none --no-checkout https://github.com/noir-lang/noir "$src"
fi
if [ ! -d "$wt" ]; then
  git -C "$src" worktree add --quiet --detach "$wt" "$commit"
fi
head=$(git -C "$wt" rev-parse HEAD)
[ "$head" = "$commit" ] || { echo "worktree $wt is at $head, expected $commit" >&2; exit 1; }
[ -z "$(git -C "$wt" status --porcelain -- . ':!docs')" ] || { echo "worktree $wt has local changes" >&2; exit 1; }

wrap() {
  local name=$1; shift
  if [ -n "${RLANE:-}" ]; then bash "$RLANE" "flag-$label-$name" -- "$@"; else "$@"; fi
}
tsv="$out/probe.tsv"
[ -s "$tsv" ] || printf 'step\trc\tcommand\n' > "$tsv"
step() {
  local name=$1; shift
  if [ -n "${ONLY:-}" ] && [[ " $ONLY " != *" $name "* ]]; then return 0; fi
  local log="$out/logs/$name.log"
  echo "== $name: $*" | tee "$log"
  (cd "$wt" && wrap "$name" cargo "+$tc" "$@" "${extra[@]}") >> "$log" 2>&1
  local rc=$?
  printf '%s\t%s\t%s\n' "$name" "$rc" "cargo +$tc $* ${extra[*]}" >> "$tsv"
  echo "   rc=$rc"
}

circuits="$(cd "$(dirname "$0")/.." && pwd)/circuits"
run() {
  local name=$1; shift
  if [ -n "${ONLY:-}" ] && [[ " $ONLY " != *" $name "* ]]; then return 0; fi
  local log="$out/logs/$name.log"
  echo "== $name: $*" | tee "$log"
  "$@" >> "$log" 2>&1
  local rc=$?
  grep -h 'Circuit output' "$log" || true
  printf '%s\t%s\t%s\n' "$name" "$rc" "$*" >> "$tsv"
  echo "   rc=$rc"
}

# 1. The field crate alone, with and without the feature.
step acir_field-build-bls       build -p acir_field --features bls12_381
step acir_field-test-bls        test  -p acir_field --features bls12_381
# 2. The two features together: assert_unique_feature must refuse.
step acir_field-build-both      build -p acir_field --features bls12_381,bn254
# 3. The ACVM stack under the feature: brillig, the solver, and its own BLS12-381 circuit test.
step brillig-test-bls           test  -p brillig --features bls12_381
step acvm-build-bls             build -p acvm --features bls12_381
step acvm-test-solver-bls       test  -p acvm --features bls12_381 --test solver
# Controls without the feature, so a failure above can be put down to the feature or not.
step brillig-test-default       test  -p brillig
step acvm-test-solver-default   test  -p acvm --test solver bls12_381_circuit
# 4. The compiler under the feature (noirc_driver forwards it to the frontend and the evaluator).
step noirc_driver-build-bls     build -p noirc_driver --features bls12_381
# 4b. The compiler with the field itself switched: the driver feature plus ACVM's.
step noirc_driver-build-blsfield build -p noirc_driver --features bls12_381,acvm/bls12_381
# 5. The nargo binary with the compiler feature only, then the probe program.
step nargo_cli-build-driver     build -p nargo_cli --features noirc_driver/bls12_381
run probe-exec-driver           "$CARGO_TARGET_DIR/debug/nargo" execute --program-dir "$circuits/flag_probe"
run probe-modulus-driver        "$CARGO_TARGET_DIR/debug/nargo" execute --program-dir "$circuits/flag_probe_modulus"
# 6. The nargo binary: nargo_cli declares no bls12_381 feature; enabling it through a dependency is the only route.
step nargo_cli-build-bls        build -p nargo_cli --features noirc_driver/bls12_381,acvm/bls12_381
# Control: the released nargo of the same version, if given, on the same program.
if [ -n "${NARGO_CONTROL:-}" ]; then
  run probe-exec-control        "$NARGO_CONTROL" execute --program-dir "$circuits/flag_probe"
  run probe-modulus-control     "$NARGO_CONTROL" execute --program-dir "$circuits/flag_probe_modulus"
fi
echo "probe table: $tsv"
cat "$tsv"
if [ -n "${EXPECT:-}" ]; then
  bash "$(dirname "$0")/flag-probe-check.sh" "$EXPECT" "$tsv" || exit 1
fi
