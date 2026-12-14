#!/usr/bin/env bash
# Wall-clock timings only: prove time of the ten benchmark cases (nbls run, development key, all threads) and the
# phase-2 ceremony steps on Howl's withdraw over phase1radix2m16. Writes into a scratch directory, never into sol/,
# so committed fixtures stay as they are. Each line carries the 1-minute load average read just before the step;
# timings are only comparable at similar load.
# Usage: scripts/timing.sh <nbls binary> <scratch dir> <repeats> <out.jsonl>
set -euo pipefail
nbls=$1; scratch=$2; reps=$3; out=$4
here="$(cd "$(dirname "$0")/.." && pwd)"
cd "$here"
export SKIP_DOTENV=1
mkdir -p "$scratch"
load() { cut -d' ' -f1 /proc/loadavg; }
T=ext/noir/test_programs/execution_success
cases="smoke:circuits/smoke merkle_p2bls:circuits/merkle_p2bls howl_withdraw:circuits/howl/withdraw
howl_deposit:circuits/howl/deposit u128_type:$T/u128_type bit_shifts_runtime:$T/bit_shifts_runtime
signed_division:$T/signed_division a_6_array:$T/a_6_array nested_array_dynamic:$T/nested_array_dynamic
bounded_vec_extend_from_bounded_vec:$T/bounded_vec_extend_from_bounded_vec"
for r in $(seq 1 "$reps"); do
  for c in $cases; do
    name=${c%%:*}; pkg=${c#*:}; w="$scratch/$name-$r"; l=$(load)
    rm -rf "$w"; "$nbls" run "$pkg" "$w" > "$w.log" 2>&1
    python3 -I -c "import json,sys; r=json.load(open(sys.argv[1])); print(json.dumps({'kind':'prove','case':sys.argv[2],'rep':int(sys.argv[3]),'load1':float(sys.argv[4]),'threads':r['threads'],'prove_s':round(r['prove_s'],3)}))" \
      "$w/report.json" "$name" "$r" "$l" >> "$out"
    rm -f "$w/pk.bin"
  done
  w="$scratch/ceremony-$r"; p1=phase1/phase1radix2m16; rm -rf "$w"; mkdir -p "$w"
  "$nbls" build circuits/howl/withdraw "$w" > /dev/null
  step() {
    local kind=$1; shift; local l; l=$(load)
    local line; line=$("$nbls" ceremony "$@" | tail -1)
    local s; s=$(sed -nE 's/.*\(([0-9.]+)s\)$/\1/p' <<< "$line")
    printf '{"kind":"ceremony","step":"%s","rep":%s,"load1":%s,"wall_s":%s}\n' "$kind" "$r" "$l" "$s" >> "$out"
  }
  step check-phase1 check-phase1 "$p1"
  step init init "$w" "$p1" "$w/p0.bin"
  for i in 1 2 3; do step "contribute-$i" contribute "$w/p$((i - 1)).bin" "$w/p$i.bin"; done
  step verify-chain verify "$w" "$p1" "$w/p3.bin"
  rm -rf "$w"
done
