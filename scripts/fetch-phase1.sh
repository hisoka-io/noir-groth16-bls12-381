#!/usr/bin/env bash
# Download Zcash Powers of Tau (BLS12-381) phase-1 files in Lagrange form, phase1radix2m{N}, and check sha256.
# Usage: scripts/fetch-phase1.sh N [N...]     (N from 10 to 16; files land in phase1/)
# The hashes below were recorded at first download (2026-12-13); `nbls ceremony check-phase1` checks each file's
# internal consistency with pairings (Lagrange sum, G1/G2 agreement, beta, and the tau chain of the H query).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
URL="https://download.z.cash/downloads/powersoftau"
declare -A SHA=(
  [10]=efd5963d83ea29d8bb6f5ac8922d40cfcbc18769686fcfeb33b80d27a84749d7
  [11]=a52646f8347f6119aab6c0922e63b609578d0aa436ee2de1a2edb7b18ab45907
  [12]=c412697f608dd56d3cc5871d6962fda30bb032352a4f5d7c100d7ed684614575
  [13]=a20e6c6a9934dc43f7d77121ee6214c7ee564789d1b9736174d881091da11387
  [14]=e48d1e478d6b8a89514abbb2eec4ea760b92d286d85795915ce41d5e5b3952b1
  [15]=90a4fdbad4714f3126cd3665f6e229d935813c6d60f990c8e9b879ed16ddf933
  [16]=fc56a479a6f3d4ef423d649a138f366b922a2f95554d14622f365350f9a92cc0
)
mkdir -p "$here/phase1"
for n in "$@"; do
  want="${SHA[$n]:-}"
  [ -n "$want" ] || { echo "no recorded hash for phase1radix2m$n" >&2; exit 1; }
  f="$here/phase1/phase1radix2m$n"
  [ -f "$f" ] || curl -sS --fail -o "$f.part" "$URL/phase1radix2m$n" && { [ -f "$f" ] || mv "$f.part" "$f"; }
  got="$(sha256sum "$f" | cut -d' ' -f1)"
  [ "$got" = "$want" ] || { echo "phase1radix2m$n sha256 mismatch: $got" >&2; exit 1; }
  echo "phase1radix2m$n ok"
done
