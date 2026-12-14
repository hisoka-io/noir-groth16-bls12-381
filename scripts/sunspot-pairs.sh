#!/usr/bin/env bash
# Prove the same Noir program with nbls (BLS12-381) and Sunspot (BN254) back to back, N times, so both see the same
# machine load. Needs a finished `nbls run <pkg> <nbls dir>` and a finished scripts/sunspot-bench.sh work dir.
# Usage: scripts/sunspot-pairs.sh <nbls binary> <nbls dir> <sunspot binary> <sunspot work dir> <name> <log dir> [N]
# Prints one TSV row per prove: pair, prover, wall_s, cpu_s (user+sys), max_rss_kb, inner_s, load_1m.
#   inner_s is the prover's own timer: nbls `prove` line (Groth16 prove only), gnark `prover done took`.
#   Both commands read the proving key from disk and solve or check the witness; wall_s and cpu_s include that.
# Set RLANE to a wrapper script path to run each prove as `bash $RLANE <name> -- <cmd...>`.
set -uo pipefail
nbls=$1; ndir=$2; sunspot=$3; sdir=$4; name=$5; logs=$6; n=${7:-5}
mkdir -p "$logs"
wrap() {
  local tag=$1; shift
  if [ -n "${RLANE:-}" ]; then bash "$RLANE" "pair-$name-$tag" -- "$@"; else "$@"; fi
}
field() { awk -F': ' -v k="$2" 'index($0, k) {print $2}' "$1" | head -1; }
row() {
  local pair=$1 prover=$2 log=$3 inner=$4
  local wall user sys
  wall=$(field "$log" 'Elapsed (wall clock)' | awk -F: '{ if (NF==3) print $1*3600+$2*60+$3; else print $1*60+$2 }')
  user=$(field "$log" 'User time (seconds)'); sys=$(field "$log" 'System time (seconds)')
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$pair" "$prover" "$wall" "$(echo "$user + $sys" | bc)" \
    "$(field "$log" 'Maximum resident set size')" "$inner" "$(cut -d' ' -f1 /proc/loadavg)"
}
printf 'pair\tprover\twall_s\tcpu_s\tmax_rss_kb\tinner_s\tload_1m\n'
for i in $(seq 1 "$n"); do
  lg="$logs/$name-nbls-$i.log"
  wrap "nbls$i" /usr/bin/time -v "$nbls" prove "$ndir" > "$lg" 2>&1 || { echo "nbls prove failed: $lg" >&2; exit 1; }
  row "$i" nbls "$lg" "$(grep -oE '^prove [0-9.]+s' "$lg" | grep -oE '[0-9.]+')"
  lg="$logs/$name-sunspot-$i.log"
  (cd "$sdir" && wrap "sunspot$i" /usr/bin/time -v "$sunspot" prove "$name.json" "$name.gz" "$name.ccs" "$name.pk") \
    > "$lg" 2>&1 || { echo "sunspot prove failed: $lg" >&2; exit 1; }
  ms=$(sed 's/\x1b\[[0-9;]*m//g' "$lg" | grep 'prover done' | grep -oE 'took=[0-9.]+' | cut -d= -f2)
  row "$i" sunspot "$lg" "$(echo "scale=3; $ms / 1000" | bc)"
done
