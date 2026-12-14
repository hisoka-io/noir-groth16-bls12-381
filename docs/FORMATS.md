# File formats

All field elements are elements of the BLS12-381 scalar field r =
0x73eda753299d7d483339d80809a1d80553bda402fffe5bfeffffffff00000001, written as 32-byte big-endian hex without a
`0x` prefix, always below r (readers reject non-canonical values).

## `r1cs.json` (`nbls-r1cs-v1`)

Written by `nbls build`. Meant for other tools (constraint analysers, other provers) as well as nbls.

```json
{
  "format": "nbls-r1cs-v1",
  "field": "BLS12-381 scalar field",
  "modulus": "73eda753...00000001",
  "source": "<package name>",
  "num_variables": 46190,
  "num_public": 18,
  "num_constraints": 46170,
  "acir_witness_of_variable": { "1": 0, "2": 1, "...": 0 },
  "constraints": [ [ A, B, C ], ... ]
}
```

- Variable 0 is the constant one. Variables 1 to `num_public` are the public inputs in statement order (the
  circuit's public parameters, then its return values, by ascending ACIR witness index). Every other variable is
  private.
- A constraint is `[A, B, C]`; each side is a list of `[variable, coefficient]` pairs. It holds when
  `<A, z> * <B, z> == <C, z>` for the full assignment z (with z[0] = 1).
- `acir_witness_of_variable` maps a variable (as a decimal string) to the ACIR witness index it carries, for every
  variable that is an ACIR witness. Variables not listed are auxiliary: bits, selectors and products the lowering
  added. Linear elimination removes some ACIR witnesses, which then appear nowhere.
- The system is the one nbls proves: after linear elimination and after dropping variables that appear in no row.
  `NBLS_NO_ELIM=1 nbls build ...` writes the system before elimination.

## `witness.json` (`nbls-witness-v1`)

`{"format": "nbls-witness-v1", "values": ["<z[0] = 1>", "<z[1]>", ...]}`, one value per variable of `r1cs.json`.

## `vk.json` (`nbls-groth16-vk-v1`)

Groth16 verifying key in EIP-2537 encoding: G1 as x || y and G2 as x.c0 || x.c1 || y.c0 || y.c1, each base-field
element in 64 bytes (16 zero bytes then 48 big-endian bytes). `neg_beta_g2`, `neg_gamma_g2` and `neg_delta_g2`
are already negated for the check e(A, B) * e(alpha, -beta) * e(L, -gamma) * e(C, -delta) == 1 with
L = ic[0] + sum x_i ic[i + 1]. `provenance` says where the key came from; every key in this repository says
`TEST KEY`.

## `proof.json` (`nbls-groth16-proof-v1`)

`proof` is the 512-byte verifier calldata A (G1, 128 bytes) || B (G2, 256 bytes) || C (G1, 128 bytes) in the same
encoding; `public_inputs` lists the statement. The generated Solidity verifier's entry point is
`verify(bytes proof, bytes32[] publicInputs) returns (bool)`.

## `pk.bin`, `vk.bin`, `proof.bin`

arkworks 0.6 `CanonicalSerialize` uncompressed encodings of `ProvingKey<Bls12_381>`, `VerifyingKey<Bls12_381>` and
`Proof<Bls12_381>` (ark-groth16 0.6). Reading them validates every point.

## Phase-2 parameter file (`nbls-phase2-v1`)

The ASCII line `nbls-phase2-v1\n`, then the 64-byte `cs_hash` (BLAKE2b-512 of the initial proving key), then the
contribution list and the proving key, both arkworks-uncompressed. A contribution is
`(delta_after: G1, s: G1, s_delta: G1, r_delta: G2, transcript: 64 bytes)` with
`transcript = BLAKE2b-512(cs_hash || previous contributions || s || s_delta)` and `r` the RFC 9380 hash of the
transcript to G2 (WB map, SHA-256, domain `nbls-groth16-bls12-381-phase2-v1`). A file with bytes after the
proving key is rejected.

## Phase-1 input (`phase1radix2m{e}`)

Zcash's Powers of Tau output in Lagrange form for a domain of m = 2^e, read in the layout of ebfull/phase2:
alpha_g1, beta_g1, beta_g2, then m G1 Lagrange coefficients, m G2 Lagrange coefficients, m alpha G1 coefficients,
m beta G1 coefficients and m - 1 G1 terms tau^i (tau^m - 1). Points use the Zcash uncompressed encoding (big-endian,
G2 coordinates as c1 || c0, three flag bits in the leading byte that must be clear). nbls checks every point is in the
prime-order subgroup and runs pairing checks of the file's internal consistency (`nbls ceremony check-phase1`).
The Lagrange basis is over the radix-2 domain arkworks uses for that size; the H-chain check fails if the order
differs.
