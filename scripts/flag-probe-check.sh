#!/usr/bin/env bash
# Compare two flag-probe tables on their step and return-code columns: the committed one first (results/flag-probe-*.tsv),
# a fresh run's second. Exit 0 only when both hold the same steps with the same codes; the command column (paths,
# toolchain label) is not compared. A changed code, a missing step and an extra step each exit 1.
# Usage: scripts/flag-probe-check.sh <expected.tsv> <actual.tsv>
set -uo pipefail
[ $# -eq 2 ] || { echo "usage: flag-probe-check.sh <expected.tsv> <actual.tsv>" >&2; exit 2; }
for f in "$1" "$2"; do [ -s "$f" ] || { echo "flag-probe-check: $f is missing or empty" >&2; exit 2; }; done
awk -F'\t' '
  NR == FNR { if (FNR > 1) want[$1] = $2; next }
  FNR > 1 { got[$1] = $2 }
  END {
    bad = 0; n = 0
    for (s in want) {
      n++
      if (!(s in got)) { print "missing step " s; bad++ }
      else if (got[s] != want[s]) { print "step " s ": rc " got[s] ", expected " want[s]; bad++ }
    }
    for (s in got) if (!(s in want)) { print "unexpected step " s; bad++ }
    if (bad) exit 1
    print "probe table matches: " n " steps, same return codes"
  }' "$1" "$2"
