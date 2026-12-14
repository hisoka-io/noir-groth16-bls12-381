"""Plant one bug at a time in the two flag probe programs, run `cargo test --test field_flag` (expect red), restore the
file byte-identical (sha256 checked) and finish with one green run.

Usage: plants-fieldflag.py <repo>
"""
import hashlib, os, subprocess, sys

repo = sys.argv[1]
PROBE = "circuits/flag_probe/src/main.nr"
MOD = "circuits/flag_probe_modulus/src/main.nr"
BLS_ORDER = "52435875175126190479447740508185965837690552500527637822603658699938581184513"
BN_ORDER = "21888242871839275222246405745257275088548364400416034343698204186575808495617"
OVERSIZED = BLS_ORDER[:-1] + "4"
PLANTS = [
  ("bls-variant-returns-254", PROBE, [("fn by_name() -> u32 {\n    255\n}", "fn by_name() -> u32 {\n    254\n}")]),
  ("bn254-variant-relabelled-bls12_381", PROBE, [("#[field(bn254)]", "#[field(bls12_381)]")]),
  ("bls-variant-deleted", PROBE, [("#[field(bls12_381)]\nfn by_name() -> u32 {\n    255\n}\n", "")]),
  ("syntax-error-in-modulus-probe", MOD, [("fn main() -> pub u32 {", "fn main( -> pub u32 {")]),
  ("bls-order-attribute-names-the-curve", MOD, [(f"#[field({BLS_ORDER})]", "#[field(bls12_381)]")]),
  ("bls-order-attribute-not-a-number", MOD, [(f"#[field({BLS_ORDER})]", "#[field(not_a_number)]")]),
  ("bn254-order-oversized-too", MOD, [(f"#[field({BN_ORDER})]", f"#[field({OVERSIZED})]")]),
]
env = dict(os.environ, SKIP_DOTENV="1")
cmd = ["cargo", "test", "--release", "--test", "field_flag"]

def run():
    p = subprocess.run(cmd, cwd=os.path.join(repo, "nbls"), env=env, capture_output=True, text=True)
    out = p.stdout + p.stderr
    return p.returncode, [l for l in out.splitlines() if l.startswith("test ")]

for name, rel, edits in PLANTS:
    path = os.path.join(repo, rel)
    orig = open(path).read()
    h0 = hashlib.sha256(orig.encode()).hexdigest()
    planted = orig
    for a, b in edits:
        assert planted.count(a) == 1, f"{name}: anchor not unique"
        planted = planted.replace(a, b)
    open(path, "w").write(planted)
    try:
        code, lines = run()
    finally:
        open(path, "w").write(orig)
    h1 = hashlib.sha256(open(path).read().encode()).hexdigest()
    print(f"== plant {name}: exit {code} ({'RED' if code != 0 else 'GREEN (plant not caught)'})")
    for l in lines:
        print("   ", l)
    print(f"   restored {rel} sha256 {h1} ({'equal' if h1 == h0 else 'DIFFERENT'})")
    assert h1 == h0, "restore failed"
code, lines = run()
print("== after restore: exit", code)
for l in lines:
    print("   ", l)
