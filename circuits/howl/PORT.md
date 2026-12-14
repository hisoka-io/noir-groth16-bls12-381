# Howl withdraw and deposit on BLS12-381

These are Howl's `withdraw` and `deposit` circuits from hisoka-io/darkpool at commit
b17ae056530b723506a46d52517793712488f491 (`packages/circuits`, Apache-2.0), ported to the BLS12-381 scalar field.
`scripts/port-howl.py` produces `shared/`, `withdraw/` and `deposit/` from a checkout of that commit; every change
it makes is listed in its header. In short:

- Hashing: Howl's tagged Poseidon2 sponge keeps its structure (IV = length * 2^64 + tag, the same tags); the
  permutation is the HorizenLabs Poseidon2 instance for BLS12-381 (t = 4, d = 5, RF = 8, RP = 56), written in Noir in
  `lib/p2bls` and checked against the reference known answer by `p2kat`.
- Keys: Grumpkin is the curve embedded in BN254's scalar field and has no counterpart here, so the key curve is
  Jubjub (twisted Edwards over BLS12-381 Fr, cofactor 8), in `lib/ed`, behind the same `grumpkin` module API.
  Points are stored as (Edwards y, Edwards x), so the field callers read as `.x` is negation-invariant as before.
  `edkat_jubjub` checks the curve code against independent Python arithmetic (`scripts/edcurves.py`).
- Cofactor rule: the statement carries the compliance key as a preimage P0 and the circuit uses [8]P0, which always
  has prime order (`policy.nr`); the authority key gets a not-small-order check. A key that enters a nullifier must
  have prime order on a cofactor curve, and clearing the cofactor is a cheap way to guarantee it.
- The LeanIMT node hash uses the sponge with tag 0, which Howl's own tests pin as plain Poseidon2.

The ported statements keep Howl's public input layout: withdraw has 18 public words, deposit 12. Values change with
the field and the curve (every hash, owner, leaf and nullifier), so the port measures what Howl's statements cost
over BLS12-381, and its witnesses come from `scripts/howl_witness.py` with test keys.

The unmodified b17ae056 circuits do not compile over BLS12-381: their vendored Poseidon library (noir-lang/poseidon)
calls BN254-only permutations from functions the BLS12-381 build still compiles, and their curve operations are
Grumpkin black boxes, which nbls would refuse in any case (they are BN254-specific and fail closed).

Leftovers of the stripped tests: `shared/` still declares some known-answer constants (`KAT_*`), `EMPTY_ROOT` and a
test helper (`payment_with`) whose values were computed over BN254. They are not meaningful on BLS12-381 and no
constraint of `withdraw` or `deposit` reads them; the port keeps them so the transformation stays mechanical.
