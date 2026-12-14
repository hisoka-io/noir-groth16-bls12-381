# noir-groth16-bls12-381

`nbls` compiles a Noir program over the BLS12-381 scalar field, lowers its ACIR to R1CS, proves it with Groth16 on
BLS12-381 (arkworks), and emits a Solidity verifier that checks the proof through the EIP-2537 precompiles. It also
runs a phase-2 trusted-setup ceremony on top of Zcash's public BLS12-381 Powers of Tau.

**Headline.** Howl's withdraw statement, ported to BLS12-381 as a cost measurement, proves as 46,170 R1CS
constraints, and its generated verifier checks the proof in the EVM for 320,097 gas through EIP-2537 (forge, Prague
rules, 18 public inputs). The lowering agrees with ACVM on 7,799 of 7,799 per-opcode cases and on 20,850 of 20,850
witness mutations across 502 programs of Noir's test corpus. Scope: Noir v1.0.0 patched for BLS12-381, the opcodes
listed under [What it covers](#what-it-covers), test keys.

**Run it:** the three commands under [Run it](#run-it) (Rust 1.89.0, forge 1.3.2); a fresh clone took 9 to 15 minutes
on 16 cores (longer under load), with a peak of about 5.2 GB of memory.

**Status: experimental; every key is a test key, for measurement only.** Development keys come from a single-party
setup drawn from one process's OS randomness, and the ceremony keys from a dry run with three local contributors on
one machine, so one operator held the development setup's secrets and the ceremony's phase-2 secrets (phase 1 is the
Zcash Powers of Tau, RESULTS section 3). Use the verifying keys and generated verifiers to measure cost and behaviour;
a key that secures value needs a ceremony with independent contributors and a published transcript.

## Headline results (details and tags in [RESULTS.md](RESULTS.md))

- The ACIR to R1CS lowering agrees with ACVM's own witness checker on 7,799 of 7,799 per-opcode cases. On 3,480 of
  them an exhaustive search over the auxiliary variables shows the R1CS is satisfiable exactly when ACVM accepts.
  Every unsupported opcode fails closed with its name, 16 of 16. Linear elimination keeps every public input in the
  constraint system; a dedicated test shows a false public input stays unprovable after elimination.
- 502 of the 573 programs in Noir v1.0.0's `execution_success` corpus run end to end, and 20,850 of 20,850 witness
  mutations get the same verdict from the R1CS (with honestly recomputed auxiliaries) and from ACVM. The other 71
  stop at a named stage: an unsupported opcode, compilation, execution, or a multi-function program.
- Ten circuits are proved, and each proof is verified by its generated Solidity verifier in the EVM (forge, Prague
  rules), among them Howl's withdraw and deposit circuits (hisoka-io/darkpool at b17ae056) ported to BLS12-381:

| Circuit | R1CS constraints | Public inputs | Prove, 16 threads (median of 3) | Verify gas (EIP-2537) |
|---|---:|---:|---:|---:|
| Howl withdraw (ported) | 46,170 | 18 | 0.48 s | 320,097 |
| Howl deposit (ported) | 10,442 | 12 | 0.21 s | 274,392 |
| nested_array_dynamic (Noir test program) | 114,252 | 1 | 0.47 s | 182,747 |
| bounded_vec_extend_from_bounded_vec (Noir test program) | 184,771 | 192 | 0.84 s | 1,422,600 |

  Prove times were taken on a shared 16-core machine at a 1-minute load average of 5 to 19 and grow with load;
  constraint counts, public inputs and gas are deterministic.
- Phase-2 dry run on Howl's withdraw over Zcash's `phase1radix2m16`: three contributors, every step checked, a
  forked chain and a tampered file rejected. The final key proves, and its verifier checks the proof at the same
  320,097 gas. The chain tests reject 14 of 14 broken or tampered chains.

## Run it

```sh
bash scripts/fetch-noir.sh && bash scripts/fetch-phase1.sh 10 16   # Noir v1.0.0 + patch; Zcash phase-1 files
(cd nbls && cargo build --release && cargo test --release)          # Rust 1.89.0 via rust-toolchain.toml
bash scripts/reproduce.sh                                           # corpus, ten benchmarks, ceremony dry run
```

Then `nbls/target/release/nbls run <noir package> <out dir>` proves any package with a `Prover.toml`. See
[REPRODUCE.md](REPRODUCE.md) for single steps, [docs/FORMATS.md](docs/FORMATS.md) for the R1CS, witness, key, proof and
ceremony file formats, and [circuits/howl/PORT.md](circuits/howl/PORT.md) for the Howl port.

## What it covers

- Lowered: `AssertZero`, `RANGE`, `AND`, `XOR`, memory blocks (reads and writes), and Brillig hints (no
  constraint). Fail closed: every other black box, including Poseidon2, SHA-256, Keccak, Blake, ECDSA and the
  Grumpkin curve operations, which are BN254-specific; call data and return data memory; multi-function programs.
  So a Noir program needs its hashes and curves written in Noir, as `circuits/howl/lib` does for Poseidon2 and
  Jubjub.
- Memory uses a linear selector per access, so its cost grows with array length times accesses. A permutation-based
  memory argument is the next lowering milestone.
- A verifier inlines one IC point per public input. About 184 public inputs fit in EIP-170's 24,576-byte code limit.

## Relation to Noir's `bls12_381` feature

nbls uses Noir's `bls12_381` cargo feature and extends it. Upstream Noir carries the feature in two layers. In
`acir_field` and the ACVM crates that forward it, it sets `FieldElement` to the BLS12-381 scalar field; it came into
the Noir repository with the ACVM merge (noir-lang/noir#2773). In `noirc_frontend` it sets the curve name that the
`#[field(...)]` attribute matches (#3045, documented in #3209); `noirc_driver` forwards the feature to the frontend
and the evaluator, and `noirc_evaluator` declares it without reading it. `nbls/Cargo.toml` turns the feature on for
`acvm`, `noirc_driver`, `noirc_frontend` and `noirc_abi`. The patch in `patches/` adds what a full compile over
BLS12-381 needs on top: the stubbed black-box solver in place of the BN254 one in the SSA and comptime interpreters,
field-generic conversion of derived generators, a field-generic u128 multiply helper and `compat::is_bn254`, a
BLS12-381 `derive_generators` that stops at compile time with a message (Pedersen generators live on Grumpkin), and
the feature switch in `nargo_cli`. Issue #5055 asks for a generic `FieldElement`, which would let a backend choose its
field without such a patch; nbls follows the cfg feature as it stands at v1.0.0.

`scripts/flag-probe.sh` builds unpatched Noir with the feature and records every step's return code;
`scripts/flag-probe-check.sh` asserts a run's codes against the committed tables `results/flag-probe-*.tsv` (the probe
calls it at the end when `EXPECT` names a table). At v1.0.0 and at master bb64d0a (2026-12-07) the results match
([RESULTS.md](RESULTS.md) section 5):

- `acir_field` builds and its 24 tests pass; `acvm` builds; brillig's 23 unit tests pass, its BLS12-381 bit-size
  test among them.
- The compiler feature alone keeps ACVM on BN254 while `#[field(bls12_381)]` functions are the ones selected. A
  nargo built this way stops in the standard library, where `derive_generators` and the u128 multiply helper carry
  a `#[field(bn254)]` variant only.
- With the field switched as well, `noirc_frontend` stops at 9 type errors in the comptime interpreter, which calls
  the BN254 black-box solver; `nargo_cli` pins `bn254` on its dependencies, so the two features meet at
  `assert_unique_feature`.
- The explicit form `#[field(<prime order>)]` reads its value as a literal of the native field, so it names smaller
  fields; the native field is named by its curve name.

`nbls/tests/field_flag.rs` checks the patched build, where the compiler's flag and ACVM's are both on: ACVM's modulus
is the BLS12-381 scalar field's order r, the `#[field(bls12_381)]` variant and the 255-bit field agree on
`circuits/flag_probe`, and the prime-order form is rejected for r itself as an oversized literal.

## Prior art: Sunspot

[Sunspot](https://github.com/reilabs/sunspot) (Reilabs, Apache-2.0) proves Noir programs with Groth16 through
gnark and verifies them on Solana. It reads the ACIR that stock nargo (1.0.0-beta.22) emits over BN254, implements
the black boxes it meets as gnark gadgets (Poseidon2 and Grumpkin among them), and has a HashCloak audit
(April to September 2026). nbls compiles Noir over BLS12-381 with the patch above, writes hashes and curves in
Noir, and verifies through EIP-2537 in the EVM. gnark also supports BLS12-381; Sunspot's commands fix BN254.

| | Sunspot 0a9f7d0 | nbls |
|---|---|---|
| Noir input | ACIR from stock nargo 1.0.0-beta.22 | Noir source, compiled by patched Noir v1.0.0 |
| Field and curve | BN254 | BLS12-381 |
| Black boxes | gnark gadgets (Poseidon2, Grumpkin, others) | Lowered: range, AND, XOR; others fail closed |
| Prover | gnark Groth16 | arkworks Groth16 |
| Verifier | Solana program (alt_bn128 syscalls) | Solidity over EIP-2537 |
| Setup | gnark dev setup; reilabs/trusted-setup for ceremonies | dev setup; `nbls ceremony` on Zcash's phase 1 |

On two shared Noir test programs (MEASURED, [RESULTS.md](RESULTS.md) section 6), Sunspot's R1CS has 151,438 and
225,733 constraints, nbls's 114,252 and 184,771 after its linear elimination; proofs are 388 and 384 bytes. In
back-to-back pairs on a loaded machine (1-minute load 31 to 66 on 16 cores), gnark's prover timer was the lower one
in 8 of 10 pairs, and nbls's whole `prove` command used 3.0 to 5.1 times Sunspot's CPU seconds and 1.5 to 8.6 times
its peak memory (DERIVED per pair from the committed tables). nbls's `prove` command spends most of its time outside
the Groth16 prover, reading a JSON R1CS (1.06 GB for the larger program), which makes a binary R1CS format the next
milestone for proving time. Howl's withdraw at b17ae056, unmodified, compiles under Sunspot to 38,334 constraints over
BN254; its BLS12-381 port here has 46,170.

## Builds on

Noir v1.0.0 (noir-lang, MIT OR Apache-2.0), patched in 15 files to build over BLS12-381. arkworks (ark-groth16
0.6, ark-bls12-381). ebfull/phase2 by Sean Bowe, the Sapling MPC tool, whose phase-2 logic `nbls ceremony` ports to
arkworks. Zcash's Powers of Tau. EIP-2537. HorizenLabs' Poseidon2 constants. gnark-crypto's Jubjub and
Bandersnatch parameters. Howl's circuits (hisoka-io/darkpool, Apache-2.0). Full list with licences in
[SOURCES.md](SOURCES.md) and [NOTICE](NOTICE).

## Licence

MIT OR Apache-2.0 ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)). The ported Howl circuits under
`circuits/howl/shared`, `withdraw` and `deposit`, and the witness builder `wbuild` that runs their shared library, are
under Howl's Apache-2.0. See [NOTICE](NOTICE).
