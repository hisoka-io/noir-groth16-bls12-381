# Reproduce

Needs: git, curl, python3 (standard library only), rustup (the Rust 1.89.0 toolchain is pinned in
`nbls/rust-toolchain.toml`), and Foundry's `forge` (tested with 1.3.2; solc 0.8.30 is fetched by forge). About 3 GB
of disk at peak (Noir sources 72 MB, phase-1 files 38 MB, the Rust build most of the rest).

## Everything

```sh
bash scripts/reproduce.sh
```

It runs the steps below, writes logs and `runs/bench.jsonl` / `runs/corpus.jsonl`, and prints the benchmark table.
Prove times vary with the machine and its load; constraint counts, public inputs, gas and every pass/fail count are
deterministic. `bash scripts/timing.sh $NBLS <scratch dir> 3 timing.jsonl` re-times proving and the ceremony steps
without touching `sol/`, writing the 1-minute load average next to each time.
Each benchmark makes a fresh development key, so the run replaces the committed test-key fixtures and verifiers in
`sol/` with new ones (`git checkout sol` restores them).

## Step by step

1. Fetch Noir v1.0.0 (commit 275d3ab1a5c916c6ea73e8d6b943f685f574500c) into `ext/noir` and apply the BLS12-381
   patch (sha256 checked): `bash scripts/fetch-noir.sh`.
2. Fetch the Zcash phase-1 files used here (sha256 checked): `bash scripts/fetch-phase1.sh 10 16`.
3. Build: `cd nbls && cargo build --release`. The binary is `nbls/target/release/nbls` (or under
   `$CARGO_TARGET_DIR`). Below, `NBLS` is its path.
4. Unit tests: `cd nbls && cargo test --release -- --nocapture` prints the per-opcode table and the elimination
   tests (RESULTS section 1) and the ceremony rejections (section 3).
5. The tests can fail: `python3 scripts/plants.py . <suite>` for `lowering`, `elimination`, `ceremony` and
   `verifier` plants one bug at a time, expects red, restores the source byte-identical and expects green at the end
   (`verifier` runs forge on the committed smoke fixture). The plants of the `bls12_381` flag test are in step 11.
6. Corpus: `python3 scripts/corpus.py $NBLS ext/noir/test_programs/execution_success runs/corpus.jsonl 50`.
7. One benchmark: `python3 scripts/bench.py $NBLS howl_withdraw circuits/howl/withdraw runs/bench.jsonl`; it runs
   `nbls run`, copies the verifier and proof into `sol/`, runs the forge suite with `NBLS_CASE=howl_withdraw` and
   reads the gas of one verify call. `python3 scripts/table.py runs/bench.jsonl` prints the table.
8. Howl witnesses: `python3 scripts/howl_witness.py $NBLS circuits/howl` rewrites the committed `Prover.toml` files
   of the ported withdraw and deposit (same seed, same output).
9. Howl port: `python3 scripts/port-howl.py <darkpool checkout at b17ae056>/packages/circuits circuits/howl`
   regenerates `circuits/howl/{shared,withdraw,deposit}`; `git diff` should then be empty. A sparse checkout of the
   two needed folders is enough:
   ```sh
   git clone --filter=blob:none --no-checkout https://github.com/hisoka-io/darkpool && cd darkpool
   git sparse-checkout set --no-cone '/packages/circuits/shared/' '/packages/circuits/standard/'
   git checkout b17ae056530b723506a46d52517793712488f491
   ```
10. Ceremony: `bash scripts/ceremony-dryrun.sh $NBLS circuits/howl/withdraw howl_withdraw_ceremony 16
    WithdrawCeremonyVerifier`.
11. Noir's `bls12_381` feature, unpatched (RESULTS section 5): `bash scripts/flag-probe.sh <lab dir> v100
    275d3ab1a5c916c6ea73e8d6b943f685f574500c 1.89.0`, and for master `bash scripts/flag-probe.sh <lab dir> master
    bb64d0a177238b6fba0ad40a2ea94adc126164f7 1.98.1 --ignore-rust-version`. Set `NARGO_CONTROL` to a released nargo
    1.0.0 for the control rows. The table lands in `<lab dir>/<label>-probe/probe.tsv`; the probe records return codes.
    Set `EXPECT=results/flag-probe-v1.0.0.tsv` (or `results/flag-probe-master-bb64d0a.tsv` for
    master) on a full run to compare the codes with the committed table, or run `bash scripts/flag-probe-check.sh
    <committed table> <probe.tsv>` afterwards: it exits 1 on a changed code, a missing step or an extra step. The
    v1.0.0 table includes the two control rows, so that run needs `NARGO_CONTROL`. The patched build's side is
    `cd nbls && cargo test --release --test field_flag` (part of step 4); `python3 scripts/plants-fieldflag.py .`
    plants seven bugs in the two probe programs one at a time, expects the test to go red, restores each file
    (sha256 checked) and ends with a green run.
12. Sunspot (RESULTS section 6): build reilabs/sunspot at 0a9f7d01070cfb8b34cbfa77e4782e18adacc096 with Go 1.24 or
    later (`cd go && go build -o sunspot ./cmd/sunspot`), copy the two programs from
    `ext/noir/test_programs/execution_success/`, then `bash scripts/sunspot-bench.sh <sunspot> <nargo 1.0.0-beta.22>
    <program dir> <out dir> 3` and `$NBLS run <program dir> <nbls dir>`, and finally `bash scripts/sunspot-pairs.sh
    $NBLS <nbls dir> <sunspot> <out dir>/work/<program> <program> <log dir> 5` for the back-to-back proving pairs.

## Using nbls on your own circuit

```sh
nbls run <package with Prover.toml> out/       # build, test-key setup, prove, verify, out/<Name>Verifier.sol
nbls difftest <package> 100                    # 100 witness mutations checked against ACVM
nbls build <package> out/ && nbls ceremony init out/ phase1/phase1radix2m<k> p0.bin   # then contribute, verify, export
```
The package must compile with the patched Noir (`ext/noir`), use only the lowered opcodes listed in the README, and
fit a phase-1 file of size 2^k at or above its constraint count plus public inputs plus one.
