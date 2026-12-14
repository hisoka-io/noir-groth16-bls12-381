#!/usr/bin/env bash
# Phase-2 dry run on one circuit: three local contributors over a Zcash phase-1 file, a coordinator check of every
# step, two broken chains that must be rejected, then the final key proves, verifies natively and in Solidity.
# Usage: scripts/ceremony-dryrun.sh <nbls binary> <package dir> <case name> <phase-1 exponent> <ContractName>
# Every key it writes is a test key: the three contributors are local processes of one machine.
set -euo pipefail
nbls=$1; pkg=$2; case=$3; exp=$4; contract=$5
here="$(cd "$(dirname "$0")/.." && pwd)"
cd "$here"
export SKIP_DOTENV=1
bash scripts/fetch-phase1.sh "$exp"
p1="phase1/phase1radix2m$exp"
w="work/$case"
rm -rf "$w"; mkdir -p "$w"
"$nbls" build "$pkg" "$w"
"$nbls" ceremony check-phase1 "$p1"
"$nbls" ceremony init "$w" "$p1" "$w/p0.bin"
for i in 1 2 3; do
  "$nbls" ceremony contribute "$w/p$((i - 1)).bin" "$w/p$i.bin"
  "$nbls" ceremony verify-step "$w/p$((i - 1)).bin" "$w/p$i.bin"
done
echo "broken chain 1: a contributor builds on p1 instead of p2"
"$nbls" ceremony contribute "$w/p1.bin" "$w/fork.bin"
if "$nbls" ceremony verify-step "$w/p2.bin" "$w/fork.bin"; then echo "FORK ACCEPTED"; exit 1; fi
echo "broken chain 2: one byte of the final parameters changed"
cp "$w/p3.bin" "$w/tampered.bin"
size=$(stat -c %s "$w/tampered.bin")
python3 -I -c "import sys; p=sys.argv[1]; b=bytearray(open(p,'rb').read()); b[int(sys.argv[2])]^=1; open(p,'wb').write(b)" \
  "$w/tampered.bin" $((size - 100))
if "$nbls" ceremony verify "$w" "$p1" "$w/tampered.bin"; then echo "TAMPERED ACCEPTED"; exit 1; fi
"$nbls" ceremony export "$w" "$p1" "$w/p3.bin"
"$nbls" prove "$w"
"$nbls" verify "$w"
"$nbls" verifier "$w" "$contract"
fx="sol/fixtures/$case"
mkdir -p "$fx"
cp "$w/proof.json" "$w/vk.json" "$fx/"
printf '{"contract": "%s", "package": "%s"}\n' "$contract" "$(basename "$pkg")" > "$fx/case.json"
cp "$w/$contract.sol" sol/src/
(cd sol && NBLS_CASE="$case" forge test && NBLS_CASE="$case" forge test --match-test test_gas_honest --gas-report)
rm -f "$w"/p0.bin "$w"/p1.bin "$w"/p2.bin "$w"/fork.bin "$w"/tampered.bin "$w"/pk.bin
echo "dry run done: $case"
