#!/usr/bin/env bash
# Prove one Noir package with Sunspot (reilabs/sunspot: Noir ACIR -> gnark Groth16 on BN254) and record sizes and times.
# Usage: scripts/sunspot-bench.sh <sunspot binary> <nargo binary> <noir package dir> <out dir> [repeats]
#   Sunspot pins its Noir version (its README names 1.0.0-beta.22); pass that nargo.
#   Writes <out dir>/<package>.json (one record) and <out dir>/logs/<package>-<stage>.log.
#   Set RLANE to a wrapper script path to run each stage as `bash $RLANE <name> -- <cmd...>`.
set -uo pipefail
sunspot=$1; nargo=$2; pkg=$(cd "$3" && pwd); out=$4; repeats=${5:-3}
name=$(basename "$pkg")
mkdir -p "$out/logs"
work="$out/work/$name"; rm -rf "$work"; mkdir -p "$work"

wrap() {
  local stage=$1; shift
  if [ -n "${RLANE:-}" ]; then bash "$RLANE" "sunspot-$name-$stage" -- "$@"; else "$@"; fi
}
# Runs a stage under /usr/bin/time -v; prints "<wall seconds> <max RSS kB>" and fails if the stage fails.
timed() {
  local stage=$1; shift
  local log="$out/logs/$name-$stage.log"
  wrap "$stage" /usr/bin/time -v "$@" > "$log" 2>&1 || { echo "stage $stage failed, see $log" >&2; return 1; }
  local wall rss
  wall=$(awk -F': ' '/Elapsed \(wall clock\)/{print $2}' "$log" | awk -F: '{ if (NF==3) print $1*3600+$2*60+$3; else print $1*60+$2 }')
  rss=$(awk -F': ' '/Maximum resident set size/{print $2}' "$log")
  echo "$wall $rss"
}

(cd "$pkg" && "$nargo" execute --silence-warnings) > "$out/logs/$name-execute.log" 2>&1 \
  || { echo "nargo execute failed, see $out/logs/$name-execute.log" >&2; exit 1; }
cp "$pkg/target/$name.json" "$pkg/target/$name.gz" "$work/"
cd "$work"

read -r compile_s compile_kb < <(timed compile "$sunspot" compile "$name.json") || exit 1
ccs=$(ls ./*.ccs | head -1)
read -r setup_s setup_kb < <(timed setup "$sunspot" setup "$ccs") || exit 1
pk=$(ls ./*.pk | head -1); vk=$(ls ./*.vk | head -1)
prove_times=(); prove_kb=0
for i in $(seq 1 "$repeats"); do
  read -r s kb < <(timed "prove$i" "$sunspot" prove "$name.json" "$name.gz" "$ccs" "$pk") || exit 1
  prove_times+=("$s"); [ "$kb" -gt "$prove_kb" ] && prove_kb=$kb
done
proof=$(ls ./*.proof | head -1); pw=$(ls ./*.pw | head -1)
read -r verify_s verify_kb < <(timed verify "$sunspot" verify "$vk" "$proof" "$pw") || exit 1
grep -qi 'error\|fail' "$out/logs/$name-verify.log" && { echo "verify log reports an error" >&2; exit 1; }

plain() { sed 's/\x1b\[[0-9;]*m//g' "$1"; }
constraints=$(plain "$out/logs/$name-compile.log" | grep -oE 'nbConstraints=[0-9]+' | tail -1 | cut -d= -f2)
# gnark's own prover timer (ms) for each repeat, which leaves out loading the proving key from disk.
gnark_ms=$(for i in $(seq 1 "$repeats"); do plain "$out/logs/$name-prove$i.log" | grep 'prover done' | grep -oE 'took=[0-9.]+' | cut -d= -f2; done | paste -sd, -)
prove_med=$(printf '%s\n' "${prove_times[@]}" | sort -g | awk '{a[NR]=$1} END{print a[int((NR+1)/2)]}')
load=$(cut -d' ' -f1 /proc/loadavg)
cat > "$out/$name.json" <<EOF
{"package": "$name", "prover": "sunspot", "curve": "bn254", "r1cs_constraints": ${constraints:-null},
 "compile_s": $compile_s, "setup_s": $setup_s, "prove_s": [$(IFS=,; echo "${prove_times[*]}")], "prove_median_s": $prove_med,
 "gnark_prover_ms": [$gnark_ms],
 "verify_s": $verify_s, "prove_max_rss_kb": $prove_kb, "setup_max_rss_kb": $setup_kb,
 "proof_bytes": $(stat -c %s "$proof"), "public_witness_bytes": $(stat -c %s "$pw"), "vk_bytes": $(stat -c %s "$vk"),
 "pk_bytes": $(stat -c %s "$pk"), "load_1m_after": $load, "threads": $(nproc)}
EOF
cat "$out/$name.json"
