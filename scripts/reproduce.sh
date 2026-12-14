#!/usr/bin/env bash
# Reproduce every headline number from a fresh clone: build nbls, run its tests, the corpus differential test, the
# benchmark of ten circuits (forge gas included) and the phase-2 dry run on Howl's withdraw.
# Needs: git, curl, rustup (installs Rust 1.89.0 from nbls/rust-toolchain.toml), python3, forge (Foundry).
# Output: runs/ (logs, bench.jsonl, corpus.jsonl). A fresh clone takes 9 to 15 minutes on 16 cores (longer under load);
# peak memory about 5.2 GB, peak disk about 3 GB.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
cd "$here"
export SKIP_DOTENV=1
mkdir -p runs
bash scripts/fetch-noir.sh
bash scripts/fetch-phase1.sh 10 16
(cd nbls && cargo build --release 2>&1 | tail -2)
target="${CARGO_TARGET_DIR:-$here/nbls/target}"
nbls="$target/release/nbls"
(cd nbls && cargo test --release -- --nocapture 2>&1 | tee "$here/runs/cargo-test.log" | grep -E 'cases|fail-closed|rejected|test result')
python3 -I scripts/corpus.py "$nbls" "$here/ext/noir/test_programs/execution_success" runs/corpus.jsonl 50 300 \
  | tee runs/corpus.log
rm -f runs/bench.jsonl
T=ext/noir/test_programs/execution_success
for c in smoke merkle_p2bls; do python3 -I scripts/bench.py "$nbls" "$c" "circuits/$c" runs/bench.jsonl | tail -1; done
for p in u128_type bit_shifts_runtime signed_division a_6_array nested_array_dynamic bounded_vec_extend_from_bounded_vec; do
  python3 -I scripts/bench.py "$nbls" "$p" "$T/$p" runs/bench.jsonl | tail -1
done
python3 -I scripts/howl_witness.py "$nbls" circuits/howl
python3 -I scripts/bench.py "$nbls" howl_withdraw circuits/howl/withdraw runs/bench.jsonl | tail -1
python3 -I scripts/bench.py "$nbls" howl_deposit circuits/howl/deposit runs/bench.jsonl | tail -1
bash scripts/ceremony-dryrun.sh "$nbls" circuits/howl/withdraw howl_withdraw_ceremony 16 WithdrawCeremonyVerifier \
  2>&1 | tee runs/ceremony-dryrun.log | grep -E 'contribution|verified|rejected|accept|verify  '
python3 -I scripts/table.py runs/bench.jsonl
