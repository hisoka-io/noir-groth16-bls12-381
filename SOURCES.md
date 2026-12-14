# Sources

Read on 2026-12-13 unless noted. "Reused" means code or data in this repository comes from the source; "learned"
means it shaped the design; "read" means consulted only.

## Reused
| Source | Licence | What |
|---|---|---|
| Noir v1.0.0, https://github.com/noir-lang/noir (commit 275d3ab1a5c916c6ea73e8d6b943f685f574500c) | MIT OR Apache-2.0 | Compiler, nargo and ACVM crates linked by nbls; ACVM's `validate_witness` is the differential-test oracle; `test_programs/execution_success` is the corpus and six of the benchmarks. Patched in 15 files (`patches/`) |
| arkworks, https://github.com/arkworks-rs (ark-groth16, ark-bls12-381, ark-ec, ark-ff, ark-poly, ark-relations, ark-serialize, ark-std, all 0.6) | MIT OR Apache-2.0 | Groth16 setup, prover, verifier; curve arithmetic; RFC 9380 hash to G2 |
| ebfull/phase2 by Sean Bowe, https://github.com/ebfull/phase2 (commit 58ebd37d9d25b6779320b0ca99b3c484b679b538) | MIT OR Apache-2.0 | Phase-2 contribution, proof of knowledge, chain and step verification, ported to arkworks in `nbls/src/ceremony.rs`; the phase1radix2m file layout |
| Zcash Powers of Tau, BLS12-381, `phase1radix2m{10,16}` from https://download.z.cash/downloads/powersoftau/ | published by the Electric Coin Company for public use; not redistributed here | Phase-1 input of the ceremony; fetched by sha256 |
| EIP-2537, https://eips.ethereum.org/EIPS/eip-2537 | CC0-1.0 | Precompile addresses, encodings, prices and the G1MSM discount table |
| Howl circuits, https://github.com/hisoka-io/darkpool (commit b17ae056530b723506a46d52517793712488f491, `packages/circuits`) | Apache-2.0 | Withdraw, deposit and their shared library, ported in `circuits/howl` |
| HorizenLabs Poseidon2, https://github.com/HorizenLabs/poseidon2 (`poseidon2_instance_bls12.rs`) | Apache-2.0 | Round constants and diagonal of the BLS12-381 t = 4 instance in `circuits/howl/lib/p2bls`, and its known answer in `p2kat` |
| gnark-crypto, https://github.com/Consensys/gnark-crypto (`ecc/bls12-381/twistededwards` and `ecc/bls12-381/bandersnatch`) | Apache-2.0 | Jubjub and Bandersnatch parameters in `circuits/howl/lib/ed` and `scripts/edcurves.py` |

## Rust dependencies of nbls
Read from `cargo metadata --locked --filter-platform x86_64-unknown-linux-gnu` in `nbls/` on 2026-12-13. Crates are
fetched by cargo and linked into the `nbls` binary; none is vendored in this repository.

Direct dependencies:

| Crate | Version | Licence |
|---|---|---|
| nargo, nargo_toml, noirc_driver, noirc_frontend, noirc_abi, noirc_artifacts, acvm (Noir, from `ext/noir`) | 1.0.0 | MIT OR Apache-2.0 |
| ark-bls12-381, ark-ec, ark-ff, ark-poly, ark-serialize | 0.6.0 | MIT OR Apache-2.0 |
| ark-groth16, ark-relations, ark-snark, ark-std | 0.6.0 | MIT/Apache-2.0 |
| rand | 0.8.8 | MIT OR Apache-2.0 |
| serde_json | 1.0.157 | MIT OR Apache-2.0 |
| hex | 0.4.3 | MIT OR Apache-2.0 |
| sha2 | 0.10.9 | MIT OR Apache-2.0 |
| blake2 | 0.10.6 | MIT OR Apache-2.0 |
| rayon | 1.12.0 | MIT OR Apache-2.0 |

Full tree: 333 crates besides nbls, 320 of them linked into the binary and 13 used at build time only; 23 of the 333
are Noir workspace crates (MIT OR Apache-2.0). Every crate carries a permissive licence (MIT, Apache-2.0, BSD,
Zlib, Unlicense, Unicode-3.0, CC0-1.0 or 0BSD, alone or as a choice), except three under MPL-2.0, which Noir's
crates pull in:

| Crate | Version | Licence | Pulled in by |
|---|---|---|---|
| imbl | 7.0.2 | MPL-2.0+ | noirc_frontend |
| imbl-sized-chunks | 0.2.0 | MPL-2.0+ | imbl |
| option-ext | 0.2.0 | MPL-2.0 | dirs-sys, via dirs and nargo_toml |

MPL-2.0 is file-level copyleft: their source stays under MPL-2.0 and is available from crates.io; this repository
modifies none of their files.

## Learned from
| Source | Licence | What |
|---|---|---|
| Bowe, Gabizon, Miers, "Scalable Multi-party Computation for zk-SNARK Parameters in the Random Beacon Model", ePrint 2017/1050 | paper | The phase-2 protocol |
| Groth, "On the Size of Pairing-based Non-interactive Arguments", ePrint 2016/260 | paper | The verifier equation |
| Hopwood, Bowe, Hornby, Wilcox, Zcash protocol specification (Jubjub) | spec | Cofactor handling for keys |
| libsnark R1CS-to-QAP reduction (as implemented in ark-groth16's `LibsnarkReduction`) | MIT | The QAP layout the ceremony reproduces |
| An earlier lab version of nbls, its BLS12-381 Noir patch and its port, by the same authors | same authors | Starting point for nbls, the patch and the port; the code here was rebuilt from it and every number here comes from this repository's own runs |

## Read only
| Source | Licence | Note |
|---|---|---|
| Sunspot (Reilabs), https://github.com/reilabs/sunspot (commit 0a9f7d01070cfb8b34cbfa77e4782e18adacc096, read and run on 2026-12-14) | Apache-2.0 | Noir ACIR to gnark Groth16 on BN254 with a Solana verifier, audited by HashCloak (2026); a related tool on another curve. Built and run outside this repository for README "Prior art" and RESULTS section 6; nothing copied |
| Noir-Groth16 (James Bachini), https://github.com/jamesbachini/Noir-Groth16 | no licence file | ACIR to iden3 R1CS on BN254; read for ideas only |
| ProveKit Groth16 PRs #427 and #447, https://github.com/worldfnd/provekit | MIT | BN254 Groth16 from ProveKit's R1CS |
| snarkjs 0.8.0 BLS12-381 verifiers (iden3) | GPL-3.0 | Not copied; the verifier here is written from EIP-2537 and the Groth16 equation |
| iden3/powersoftau-bls12-381 | no licence file | Power-28 BLS12-381 phase 1 (154.6 GB per file); smaller Zcash files used instead |
| Tacit (z0r0z/tacit) ShieldedPoolV2 | MIT | A Circom Groth16 on BLS12-381 verifier on EIP-2537, a gas reference point |
| noir-lang/poseidon v0.1.1 to v0.4.0, noir-lang/noir-bignum v0.8.3 and v0.11.0, noir-lang/noir_bigcurve, zk-kit.noir binary-merkle-root v0.0.2 | MIT or Apache-2.0 | Tried as benchmarks; they do not compile with Noir v1.0.0 over BLS12-381 (RESULTS section 4) |
| Noir issue #5055, https://github.com/noir-lang/noir/issues/5055 (read 2026-12-14) | | The upstream discussion of a generic field element |
| Noir PRs #2773, #3045, #3209 and #5119, https://github.com/noir-lang/noir (read 2026-12-14) | MIT OR Apache-2.0 | History of the `bls12_381` feature and the `#[field(...)]` attribute (RESULTS section 5) |
| Noir master at bb64d0a177238b6fba0ad40a2ea94adc126164f7 (2026-12-07) | MIT OR Apache-2.0 | Built unpatched with the feature by `scripts/flag-probe.sh` (RESULTS section 5) |
