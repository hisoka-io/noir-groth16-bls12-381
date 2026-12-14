# Results

Every number carries a tag: **MEASURED** (run here; command and output file named), **DERIVED** (arithmetic on
measured numbers, formula shown), **READ** (from a cited source) or **INFERRED** (reasoning). Measured on one
machine: 16 cores, Linux (WSL2), Rust 1.89.0, forge 1.3.2, solc 0.8.30 with evm_version prague (section 5 names its
other toolchains); RAM was 47 GiB for sections 1 to 4 and 52 GiB for sections 5 and 6 (`free -g`). Every key used is a
test key, for measurement only (README, Status).

## 1. The lowering agrees with ACVM

Oracle: ACVM's own `validate_witness` (Noir v1.0.0, `acvm/src/compiler/validator.rs`), which checks a complete
witness against every constraint of a circuit.

**Per opcode** (`cargo test --release --test opcodes`, `nbls difftest`; seed 20261213) [MEASURED]:

| Family | Cases | ACVM accepts | R1CS with honest auxiliaries agrees | Exhaustive auxiliary search | Search agrees |
|---|---:|---:|---:|---:|---:|
| AssertZero (0 to 3 product terms) | 400 | 119 | 400 of 400 | 400 | 400 of 400 |
| RANGE (0 to 300 bits, witness and constant inputs) | 1,079 | 554 | 1,079 of 1,079 | 764 | 764 of 764 |
| AND / XOR (1 to 254 bits) | 6,020 | 482 | 6,020 of 6,020 | 2,016 | 2,016 of 2,016 |
| Memory (1 to 4 cells, 1 to 3 reads and writes, out-of-range indices) | 300 | 204 | 300 of 300 | 300 | 300 of 300 |

"Exhaustive auxiliary search" enumerates every assignment of the boolean auxiliaries (bits and selectors) and
derives each product auxiliary from its row, so a "no" proves no auxiliary assignment satisfies the R1CS: on those
3,480 cases the R1CS is satisfiable exactly when ACVM accepts. Unsupported opcodes: 16 of 16 fail closed with a
named error (AES128Encrypt, Blake2s, Blake3, EcdsaSecp256k1, EcdsaSecp256r1, MultiScalarMul, EmbeddedCurveAdd,
Keccakf1600, RecursiveAggregation, Poseidon2Permutation, Sha256Compression, Call, call data and return data memory,
AND on 255 bits, XOR on 0 bits); a Brillig call adds no row, as ACVM's validator ignores it.

**The test can fail** (`python3 scripts/plants.py . lowering`) [MEASURED]: 7 of 7 planted bugs turn it red (booleanity
row dropped, selector-sum row dropped, wrong XOR coefficient, sign error in AssertZero, a range one bit short, a
Poseidon2 black box lowered to nothing, a memory write without its selector), and the file is restored byte-identical
(sha256 checked) before the final green run. Two plants (booleanity, selector sum) are caught only by the exhaustive
search, not by the honest-auxiliary comparison.

**Linear elimination keeps public inputs bound** (`cargo test --release --test elimination`) [MEASURED]. Elimination
solves rows of the form `linear == 0` for a private variable and substitutes it away; a public variable must never
be the one solved for, or it would leave every row and a proof would verify for any value of it. Three tests: a
hand-built system (`x * x == 9`, `x + 1 == y`, `y` public) where `y = 11` stays unsatisfiable for 23 of 23 tried
values of `x` after elimination; 300 random systems with 1 to 3 public variables in which 399 rows are eliminated and
0 public variables are; and the same statement as a Noir package (`circuits/pubelim`) built by `nbls`, where
setting the public input to 11 leaves the reduced system unsatisfied. `nbls build` and `nbls difftest` also fail
closed if elimination ever removes a public variable. The test can fail (`python3 scripts/plants.py . elimination`):
2 of 2 plants turn it red, one letting elimination pick public variables and one doing that with the fail-closed
guard switched off (then the two semantic tests alone catch it), restored byte-identical before the final green run.

**Whole programs** (`python3 scripts/corpus.py <nbls> ext/noir/test_programs/execution_success runs/corpus.jsonl 50`,
which writes one line per program; totals in `results/corpus-summary.json`) [MEASURED], 573 programs of Noir v1.0.0's
`execution_success` corpus compiled over BLS12-381:

| Outcome | Programs |
|---|---:|
| pass: executes, lowers, honest witness satisfies the R1CS, every mutation agrees | 502 |
| unsupported opcode, fails closed with its name | 33 |
| does not compile over BLS12-381 (among them Pedersen hashes on Grumpkin and the noir-lang/poseidon library) | 19 |
| multi-function program (`#[fold]`), fails closed | 10 |
| execution fails (among them `modulus` and `field_attribute`, which test BN254 values) | 8 |
| package without a Prover.toml (a workspace) | 1 |

Across the 502: 20,850 single-witness mutations, of which ACVM rejects 14,879; the R1CS verdict, with the
auxiliary variables recomputed honestly from the mutated witness, agrees with ACVM's on 20,850 of 20,850, and linear
elimination keeps satisfiability on 20,850 of 20,850 (the reduced system holds exactly when the full one holds after
the eliminated variables are rebuilt from their definitions). The 33 fail-closed programs stop at: Blake3 7, call
data memory 7, ECDSA secp256r1 5, ECDSA secp256k1 4, MultiScalarMul 3, Blake2s 2, EmbeddedCurveAdd 2, AES128 1,
SHA-256 compression 1, Poseidon2 1. Largest program that passes:
267,269 R1CS rows before elimination. Scope: this whole-program check compares verdicts under honest auxiliaries;
the existential search over auxiliaries runs in the per-opcode suite above. Of the 502, 85 have an empty witness (no
mutation possible) and 89 more have no mutation that ACVM rejects, so 328 of 502 contribute rejected mutations
[DERIVED from the per-program lines of `runs/corpus.jsonl`: `mutations` equal to 0, and `acvm_rejects` equal to 0;
a re-run after the elimination guard was added gave identical totals, MEASURED].

## 2. Benchmarks: ten circuits proved and verified in the EVM (forge)

`python3 scripts/bench.py <nbls> <case> <package> results/bench.jsonl` per case (raw lines in `results/bench.jsonl`,
written before the return-data test was added, so their `forge_tests_passed` reads 10 of the 11 tests below)
[MEASURED]. Prove time is ark-groth16 0.6 on 16 threads with a development key, the median of 3 runs of
`scripts/timing.sh` at a 1-minute load average of 5 to 19 on the shared machine; verify gas is forge's execution
gas of one honest `verify` call (`forge test --match-test test_gas_honest --gas-report`); every case also passes the
11 forge tests of `sol/test/Verifier.t.sol` (honest proof accepted; each public input and each proof word bound;
inputs at or above r, wrong lengths, an all-zero proof and swapped points rejected; fails closed when any precompile
is absent; the pairing result alone rejects a wrong input; each precompile's return-data length check is
load-bearing). For the four cases with no public input, 3 of the 11 tests have nothing to check (input binding,
input range, pairing result alone), and the absent-precompile and return-data tests cover only the pairing, since
those verifiers make no G1MSM or G1ADD call.

The verifier tests can fail (`python3 scripts/plants.py . verifier`, on `SmokeVerifier.sol`) [MEASURED]: 5 of 5
plants turn them red (return-data length check removed for the pairing, for G1MSM and for G1ADD; input range check
removed; pairing result ignored), restored byte-identical before the final green run. The return-data tests point
one precompile call at a stand-in contract: with the pairing answered by a stand-in that returns 1, the honest proof
verifies (control); the same copy rejects when G1MSM or G1ADD returns no data, and a pairing answer of 64 bytes
instead of 32 is rejected.

| Case | Source | ACIR opcodes | R1CS constraints | Public inputs | Prove (s) | Verify gas | Verifier runtime (B) |
|---|---|---:|---:|---:|---:|---:|---:|
| u128_type | Noir v1.0.0 test program | 204 | 5,204 | 0 | 0.11 | 169,700 | 1,462 |
| bit_shifts_runtime | Noir v1.0.0 test program | 467 | 2,430 | 0 | 0.12 | 169,700 | 1,462 |
| signed_division | Noir v1.0.0 test program | 181 | 2,307 | 0 | 0.12 | 169,700 | 1,461 |
| a_6_array | Noir v1.0.0 test program | 404 | 14,500 | 0 | 0.16 | 169,700 | 1,463 |
| nested_array_dynamic | Noir v1.0.0 test program | 2,356 | 114,252 | 1 | 0.47 | 182,747 | 1,792 |
| bounded_vec_extend_from_bounded_vec | Noir v1.0.0 test program | 2,393 | 184,771 | 192 | 0.84 | 1,422,600 | 25,453 |
| howl_withdraw | Howl b17ae056, ported | 53,288 | 46,170 | 18 | 0.48 | 320,097 | 3,899 |
| howl_deposit | Howl b17ae056, ported | 11,566 | 10,442 | 12 | 0.21 | 274,392 | 3,154 |
| merkle_p2bls | this repo: depth-32 Merkle path, Poseidon2 on BLS12-381 | 22,465 | 16,992 | 1 | 0.34 | 182,747 | 1,793 |
| smoke | this repo: arithmetic, comparison, array read | 1,367 | 2,024 | 2 | 0.10 | 193,807 | 1,916 |

Verify gas depends only on the number of public inputs [DERIVED from EIP-2537 prices, READ
https://eips.ethereum.org/EIPS/eip-2537]: pairing check of 4 pairs = 32,600 x 4 + 37,700 = 168,100; G1MSM of k
points = k x 12,000 x discount(k) / 1,000; G1ADD = 375. For withdraw (k = 18, discount 669): 168,100 + 144,504 +
375 = 312,979 in precompiles, so 7,118 of the 320,097 is EVM overhead. With no public input the verifier skips the
MSM and the addition: 169,700 = 168,100 + 1,600 overhead.

Size limit: the 192-input verifier's runtime (25,453 B) is above EIP-170's 24,576 B, because each IC point is
inlined. Each input adds (25,453 - 1,793) / 191 = 124 B of runtime, so about 184 public inputs fit
[DERIVED: 1 + (24,576 - 1,793) / 124]; a larger statement needs the IC table in a separate data contract, or
EIP-7954's larger code limit.

Constraint counts by opcode family for each case are in `sol/fixtures/<case>/report.json`.

Repeatability: a fresh clone running `scripts/reproduce.sh` gave the same constraint counts, public inputs, verify
gas and pass counts on every case, and verifier runtime moved by up to 16 B, since each development key has
different constants (25,453 B, then 25,469 B) [MEASURED]. Prove times depend on machine load: across the 3 timing
runs the largest single spread was howl_withdraw at 0.46 to 1.35 s (1-minute load 5 to 18), and a run at load 31 to
44 measured 2.4 to 5 times the medians above. Quote them only with the load they were taken at
(`scripts/timing.sh` writes it next to each time). After the added tests, a fresh clone running
`scripts/reproduce.sh` (a new Rust build included) took 412 s wall at a 1-minute load of 4 to 15, with identical
constraint counts, public inputs and gas and 11 of 11 forge tests passing on every case [MEASURED].

**Howl at b17ae056.** The ported withdraw has 46,170 R1CS constraints and verifies for 320,097 gas; the deposit
10,442 and 274,392 [MEASURED above]. A side-by-side with Howl's own UltraHonk verifiers, measured from public logs at
the same commit, is the next comparison milestone. The unmodified b17ae056 circuits do not
compile over BLS12-381 (their vendored noir-lang/poseidon library) [MEASURED, `nbls build` on an unmodified copy].

## 3. Phase-2 ceremony on a public phase 1

Phase 1: Zcash Powers of Tau (BLS12-381) in Lagrange form, `phase1radix2m10` (590,112 B) and `phase1radix2m16`
(37,749,024 B), sha256 in `scripts/fetch-phase1.sh`. `nbls ceremony check-phase1` accepts both: every point in the
prime-order subgroup, Lagrange coefficients summing to the generator, G1 and G2 coefficients agreeing, beta
consistent, the H terms a tau chain over arkworks' radix-2 domain order, and H_0 = Z(tau) [MEASURED]. That the tau
chain holds over arkworks' domain order shows the file's Lagrange basis matches the domain ark-groth16 proves over.

Dry run on Howl's withdraw (`bash scripts/ceremony-dryrun.sh <nbls> circuits/howl/withdraw howl_withdraw_ceremony
16 WithdrawCeremonyVerifier`) [MEASURED]: three local contributions, each accepted by the coordinator's step check,
then the full chain verified. Timings, median of 3 runs of `scripts/timing.sh` at a 1-minute load average of 5 to
19: phase-1 check 2.6 s; initial parameters 20.7 s; contributions 2.3 to 2.4 s each; full chain verification
21.8 s.
Rejected: a contribution built on contribution 1's file instead of contribution 2's (step check), and the final file
with one byte changed (decoding rejects the point). The exported key proves, verifies natively, and its generated
Solidity verifier passes the 11 forge tests at 320,097 gas, the same as the development key.

Chain tests (`cargo test --release --test ceremony`, on `phase1radix2m10`) [MEASURED]: an honest three-contributor
chain is accepted and its key proves and verifies; a proof made with the initial parameters (delta = 1) fails under
the final key; 14 of 14 broken or tampered chains are rejected (fork, dropped contribution, reordered contributions,
tampered L query against the chain and against the step, tampered H query, delta changed without a proof of
knowledge, parameters of another circuit, tampered IC, edited transcript, an earlier record rewritten inside a step,
a whole chain run under another cs_hash, a step that switches the cs_hash, truncated file); 3 of 3 corrupted phase-1
files are rejected (flipped byte, misplaced coefficient, broken tau chain).
The test can fail (`python3 scripts/plants.py . ceremony`): 7 of 7 planted bugs turn it red (proof-of-knowledge check
removed, L check removed, transcript check removed, step prefix check removed, IC check removed, cs_hash check
removed from the chain check, cs_hash check removed from the step check), restored byte-identical before the final
green run. The two cs_hash cases keep every query and proof of knowledge consistent, so only the cs_hash comparison
rejects them.

Scope of the dry run: the three contributors are processes on one machine and the phase-1 file is checked for
internal consistency, not replayed against the Zcash transcript; it shows the tooling works and fails closed, and a
real ceremony needs independent contributors and a published transcript [INFERRED].

## 4. Coverage of public Noir libraries

Three public libraries were tried as benchmark circuits and do not compile with Noir v1.0.0 over BLS12-381
[MEASURED]: noir-lang/noir-bignum (v0.8.3 and v0.11.0) and noir-lang/noir_bigcurve depend on noir-lang/poseidon
(v0.1.1 to v0.4.0), whose `hash_1` to `hash_16` call permutations gated to BN254; zk-kit.noir's binary-merkle-root
(PSE, binary-merkle-root-v0.0.2, and the hisoka-io fork) uses the `u1` type that Noir v1.0.0 removed. The six
public circuits above are therefore Noir's own test programs, chosen to cover every lowering rule (wide and narrow
ranges, AND and XOR, ROM reads, RAM writes, 0 to 192 public inputs).

Re-check [MEASURED]: a one-line `bin` package that imports each library, built with `nbls build`, fails at
noir-lang/noir-bignum ce4cc8fbbe48faf5fe5e4b0e572c5a938861fcf9 and noir-lang/noir_bigcurve
64f070fb06e81d48acad335126a52b3d6120774c (both through noir-lang/poseidon v0.3.0: `Could not resolve 'x5_2'` to
`x5_N`), and at the hisoka-io fork of zk-kit.noir 200e736662008f83769a09c507185832f8c5d35a (binary-merkle-root:
"`u1` has been removed, use `bool` instead"). Building these libraries over BLS12-381 needs a field-generic
noir-lang/poseidon, the next library milestone.

## 5. Noir's `bls12_381` feature, unpatched

`scripts/flag-probe.sh` builds upstream Noir without the patch, with its `bls12_381` cargo feature, at v1.0.0
(275d3ab) with Rust 1.89.0 and at master bb64d0a (2026-12-07) with Rust 1.98.1 and `--ignore-rust-version`
(master asks for 1.100.0). The master table's command column names `+1.98.1` on three rows and `+stable` on nine (the
other two run the built nargo); `stable` was that same 1.98.1 build (48a229cea) when the `+1.98.1` rows ran, and
REPRODUCE step 11 pins 1.98.1. Return codes per step are in `results/flag-probe-v1.0.0.tsv` and
`results/flag-probe-master-bb64d0a.tsv`.

The probe records the codes; `scripts/flag-probe-check.sh <committed table> <fresh table>` asserts them: it exits 1 on
a changed code, a missing step or an extra step, and the probe runs it at the end when `EXPECT` names a committed
table. It accepts each committed table against a re-run of the probe at that pin (16 of 16 and 14 of 14 step codes
equal) and rejects 3 of 3 planted differences (one code changed, one step removed, one step added); a changed command
column alone is accepted [MEASURED]. Both pins give the same result at every step run on both [MEASURED]:

| Step | Result |
|---|---|
| `acir_field` build, feature on | compiles; one warning: `ark_bn254` stays a dependency and goes unused |
| `acir_field` tests, feature on | 24 of 24 pass |
| `acir_field` with `bn254` and `bls12_381` | refused by `assert_unique_feature`, as designed |
| `acvm` build, feature on | compiles |
| `brillig` tests, feature on | 23 of 23 unit tests pass, `test_bitsize_to_u32_field_bls12_381` among them; 4 README doctests fail, the same 4 as in the default build (22 of 22 unit tests there) |
| `acvm` solver tests, feature on | the test file stops at 5 type errors: its helpers are typed to BN254 Fr |
| `acvm` solver test `bls12_381_circuit`, default build | passes: it runs ACVM over `GenericFieldElement<ark_bls12_381::Fr>` with the feature off |
| `noirc_driver` build, compiler feature only | compiles; `cargo tree` shows no ark-bls12-381 in this build (it appears once `acvm/bls12_381` is added), so ACVM stays on BN254 |
| `nargo_cli` build, compiler feature only | compiles |
| that nargo on `circuits/flag_probe` | stops at 4 standard-library errors: `derive_generators` (3 uses) and `wrapping_mul128_hlp` carry only a `#[field(bn254)]` variant |
| `noirc_driver`, compiler and ACVM features | stops at 9 type errors in `noirc_frontend`'s comptime interpreter (`builtin.rs`, `foreign.rs`), which calls the BN254 black-box solver |
| `nargo_cli`, compiler and ACVM features | refused by `assert_unique_feature`: `nargo_cli/Cargo.toml` enables `bn254` on `acvm`, `noirc_driver` and `noirc_frontend` |

The `#[field(...)]` attribute selects by curve name through a constant set by the compiler feature
(`noirc_frontend/src/hir/def_collector/dc_mod.rs:1573-1588` at v1.0.0) and by prime order through ACVM's
`FieldElement::modulus()`, so the two forms follow different features [READ]. The prime-order form reads its value
as an integer literal of the native field: released nargo 1.0.0 rejects both BN254's and BLS12-381's order with
"Integer literal is too large" (`circuits/flag_probe_modulus`) [MEASURED], and nbls's build rejects BLS12-381's own
order the same way (`nbls/tests/field_flag.rs`) [MEASURED]. Released nargo 1.0.0 returns `(254, 254)` on
`circuits/flag_probe` [MEASURED]. No workflow under `.github/` and no `justfile` recipe names the feature at either
pin [MEASURED, grep].

History [READ, GitHub, 2026-12-14]: the feature in `acir_field` arrived with "Migrate ACVM without merging flakes"
(noir-lang/noir#2773, 2023-09-21); #3045 (merged 2023-10-09) added the `#[field(...)]` attribute and
`FieldOptions::is_native_field`; #3209 (merged 2023-10-19) documented the attribute; #5119 moved `is_native_field`
into `noirc_frontend`. Issue #5055 (opened 2024-05-19, open on 2026-12-14, label `backend`) asks for a generic
`FieldElement` so a backend can choose its field without changing feature flags across the crates.

nbls's patched build, `nbls/tests/field_flag.rs` [MEASURED, 3 of 3 pass]: ACVM's modulus equals ark-bls12-381's
Fr modulus and `max_num_bits` is 255; on `circuits/flag_probe` the kept variant is the `bls12_381` one (255) and
`modulus_num_bits` is 255; on `circuits/flag_probe_modulus` the build stops with exactly two diagnostics, the
unresolved function and "Integer literal is too large (value exceeds limit of r - 1)" for BLS12-381's order, and
raises none for BN254's order, which is below r. Plants (`python3 scripts/plants-fieldflag.py .`): 7 of 7 turn a test
red (the `bls12_381` variant returning 254, the `bn254` variant relabelled `bls12_381`, the `bls12_381` variant
deleted, a syntax error in the modulus probe, BLS12-381's order replaced by the curve name or by a non-number, BN254's
order made oversized as well), each file restored byte-identical (sha256 checked) before the final green run. The test
of ACVM's modulus compares two library constants; its plant, a rebuild with the feature removed, is the next test
milestone.

## 6. Sunspot on shared programs

Sunspot at reilabs/sunspot 0a9f7d0 (2026-10-06), built with Go 1.27.5; its input is ACIR from nargo
1.0.0-beta.22, the version its README names. nbls takes the same Noir source through patched Noir v1.0.0. The
two compilers and fields differ, so the R1CS sizes compare whole pipelines rather than one lowering.
`scripts/sunspot-bench.sh` and `scripts/sunspot-pairs.sh` produce the numbers; development keys on both sides.

| Program | Sunspot R1CS (BN254) | nbls R1CS (BLS12-381) | Sunspot proof | nbls proof | Sunspot pk | nbls pk |
|---|---:|---:|---:|---:|---:|---:|
| nested_array_dynamic | 151,438 | 114,252 | 388 B | 384 B | 59.6 MB | 66.2 MB |
| bounded_vec_extend_from_bounded_vec | 225,733 | 184,771 | 388 B | 384 B | 83.9 MB | 113.3 MB |

[MEASURED]. Sunspot's `verify` accepts the last proof of each benchmark run; nbls's `prove` checks every proof
natively before writing it. Sunspot's setup took 17.3 s on nested_array_dynamic and 13.7 s on
bounded_vec_extend_from_bounded_vec, one run each, at a 1-minute load of 67.4 and 42.6 after the run
(`results/sunspot/*.json`).

Proving, back to back in five pairs per program, each command reading its proving key from disk [MEASURED,
1-minute load 31 to 66 on 16 cores, so the times are high and noisy]:

| Program | Prover timer, nbls (s) | Prover timer, gnark (s) | CPU of `prove`, nbls (s) | CPU of `prove`, Sunspot (s) | Peak RSS, nbls | Peak RSS, Sunspot |
|---|---|---|---:|---:|---:|---:|
| nested_array_dynamic | 0.42, 0.77, 2.34, 2.29, 2.89 | 0.88, 0.90, 0.78, 0.87, 0.42 | 30.0 to 31.6 | 9.4 to 10.0 | 0.62 GB | 0.35 to 0.40 GB |
| bounded_vec_extend_from_bounded_vec | 0.93, 5.76, 4.77, 6.38, 4.03 | 0.69, 1.18, 1.57, 1.41, 1.68 | 59.6 to 62.7 | 12.0 to 12.9 | 3.58 GB | 0.42 to 0.46 GB |

The nbls timer covers the Groth16 prove alone; gnark's `prover done` timer is its own. gnark's was the lower one in
8 of 10 pairs. Per pair, nbls's whole `prove` command used 3.0 to 5.1 times Sunspot's CPU seconds (3.0 to 3.3 on
nested_array_dynamic, 4.8 to 5.1 on the larger program) and 1.5 to 8.6 times its peak memory (1.5 to 1.8 and 7.7 to
8.6) [DERIVED: nbls divided by Sunspot within each pair of `results/sunspot/pairs-*.tsv`]. Wall and CPU time of the
whole command include reading the keys and the R1CS; nbls reads its R1CS and witness as JSON (`r1cs.json` is 1.06 GB
for the larger program, against a 113 MB proving key), and its command runs 3 to 18 times its prover timer, so the
JSON read is the likely main cost [INFERRED from the sizes and times]. A binary R1CS format is the next milestone for
nbls's proving time. On a quieter machine (1-minute load 5 to 19) nbls's prover timer for these programs was 0.47 s
and 0.84 s (section 2).

Howl's withdraw at b17ae056, unmodified (Poseidon2 and Grumpkin black boxes, 715 ACIR opcodes from nargo
1.0.0-beta.22), compiles under Sunspot to 38,334 constraints over BN254 in 0.3 s [MEASURED]; the BLS12-381 port in
`circuits/howl` has 46,170 (section 2). It was compiled, not proved: a BN254 witness for it comes from Howl's own
wallet code, which this repository leaves out.
