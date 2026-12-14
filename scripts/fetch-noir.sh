#!/usr/bin/env bash
# Fetch Noir v1.0.0 at a pinned commit into ext/noir and apply the BLS12-381 patch.
# Usage: scripts/fetch-noir.sh            (idempotent; refuses a tree at another commit or with other changes)
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
NOIR_URL="https://github.com/noir-lang/noir"
NOIR_TAG="v1.0.0"
NOIR_COMMIT="275d3ab1a5c916c6ea73e8d6b943f685f574500c"
PATCH="$here/patches/noir-v1.0.0-bls12_381.patch"
PATCH_SHA256="c309fa77f54cd5fd8e387e571124f576cf58bec7f87262fe0494c45e69b378a9"
dest="$here/ext/noir"

got="$(sha256sum "$PATCH" | cut -d' ' -f1)"
[ "$got" = "$PATCH_SHA256" ] || { echo "patch sha256 mismatch: $got" >&2; exit 1; }

if [ ! -d "$dest/.git" ]; then
  mkdir -p "$here/ext"
  # docs/ is left out of the checkout: it is not needed to build and it carries an upstream env template.
  git -c advice.detachedHead=false clone --quiet --depth 1 --filter=blob:none --no-checkout \
    --branch "$NOIR_TAG" "$NOIR_URL" "$dest"
  git -C "$dest" sparse-checkout set --no-cone '/*' '!/docs/'
  git -c advice.detachedHead=false -C "$dest" checkout --quiet "$NOIR_COMMIT"
fi
head="$(git -C "$dest" rev-parse HEAD)"
[ "$head" = "$NOIR_COMMIT" ] || { echo "ext/noir is at $head, expected $NOIR_COMMIT" >&2; exit 1; }

if git -C "$dest" apply --reverse --check "$PATCH" 2>/dev/null; then
  echo "patch already applied"
else
  [ -z "$(git -C "$dest" status --porcelain)" ] || { echo "ext/noir has local changes; remove it and re-run" >&2; exit 1; }
  git -C "$dest" apply "$PATCH"
  echo "patch applied"
fi
echo "noir $NOIR_TAG $head with patch $PATCH_SHA256"
