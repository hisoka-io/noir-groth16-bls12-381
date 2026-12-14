"""Plant one bug at a time in an nbls source file, run the matching test (expect red), restore the file byte-identical
(sha256 checked), and finally run the test once more (expect green).

Usage: plants.py <repo> lowering|ceremony|elimination|verifier
"""
import hashlib, os, subprocess, sys

repo, suite = sys.argv[1], sys.argv[2]

LOWERING = {
  "no-booleanity": ('        self.r.push(Lin::var(b), Lin { terms: vec![(Fr::from(1u64), b)], constant: -Fr::from(1u64) }, Lin::zero());\n', ''),
  "no-selector-sum": ('        self.r.push(sum_s, Lin::one(), Lin::one());\n', '        let _ = sum_s;\n'),
  "xor-wrong-coefficient": ('out.terms.push((-pow.double(), p));', 'out.terms.push((-pow, p));'),
  "assert-zero-sign": ('                        lin.scaled(-Fr::from(1u64)),', '                        lin.clone(),'),
  "range-drops-top-bit": ('                    ctx.decompose(&x, *num_bits);', '                    ctx.decompose(&x, *num_bits - 1);'),
  "poseidon2-fails-open": [
    ('        Opcode::BlackBoxFuncCall(BlackBoxFuncCall::RANGE { .. }) => None,', '        Opcode::BlackBoxFuncCall(BlackBoxFuncCall::RANGE { .. } | BlackBoxFuncCall::Poseidon2Permutation { .. }) => None,'),
    ('            Opcode::BrilligCall { .. } => "brillig_call".into(),', '            Opcode::BrilligCall { .. } => "brillig_call".into(),\n            Opcode::BlackBoxFuncCall(BlackBoxFuncCall::Poseidon2Permutation { .. }) => "poseidon2".into(),'),
  ],
  "write-ignores-selector": ('                            ctx.r.push(Lin::var(*s), diff, Lin::var(p));', '                            ctx.r.push(Lin::one(), diff, Lin::var(p));'),
}

CEREMONY = {
  "no-proof-of-knowledge": [
    ("""        if !same_ratio((c.s, c.s_delta), (r, c.r_delta)) {
            return Err(format!("contribution {i}: proof of knowledge fails"));
        }
        if !same_ratio((delta, c.delta_after), (r, c.r_delta)) {
            return Err(format!("contribution {i}: delta does not follow from the previous delta"));
        }""", ""),
  ],
  "no-L-check-in-chain": [
    ("""    if !same_ratio((new_l, old_l), (G2Affine::generator(), b.vk.delta_g2)) {
        return Err("L query is not the initial L divided by delta".into());
    }""", "    let _ = (new_l, old_l);"),
  ],
  "no-transcript-check": [
    ("""        if t != c.transcript {
            return Err(format!("contribution {i}: transcript does not match the chain before it"));
        }""", ""),
  ],
  "no-prefix-check-in-step": [
    ("""    if after.contributions.len() != before.contributions.len() + 1 {""", """    if false {"""),
    ("""    if after.contributions[..before.contributions.len()] != before.contributions[..] {""", """    if false {"""),
  ],
  "no-IC-check": [
    ("""        || a.vk.gamma_abc_g1 != b.vk.gamma_abc_g1
    {
        return Err("alpha, beta, gamma or IC changed".into());
    }
    if a.h_query.len()""", """    {
        return Err("alpha, beta, gamma or IC changed".into());
    }
    if a.h_query.len()"""),
  ],
}

CEREMONY.update({
  "no-cs-hash-check-in-chain": [
    ("""    let (a, b) = (&initial.pk, &current.pk);
    if initial.cs_hash != current.cs_hash {""", """    let (a, b) = (&initial.pk, &current.pk);
    if false {"""),
  ],
  "no-cs-hash-check-in-step": [("""    if before.cs_hash != after.cs_hash {""", """    if false {""")],
})

ELIM_FILTER = ("            .filter(|(_, id)| *id >= num_public)\n", "            .filter(|(_, _id)| true)\n")
ELIMINATION = {
  "publics-eliminable": ELIM_FILTER,
  "publics-eliminable-and-guard-off": [
    ELIM_FILTER,
    ("    match elim.iter().find(|e| e.var < num_public) {", "    match elim.iter().find(|e| e.var < num_public && false) {"),
  ],
}

PAIRING_OK = "ok := and(and(s, eq(returndatasize(), 32)), eq(mload(0x00), 1))"
VERIFIER = {
  "pairing-no-return-length": (PAIRING_OK, "ok := and(s, eq(mload(0x00), 1))"),
  "msm-no-return-length": ("acc, 128)\n            lok := and(lok, eq(returndatasize(), 128))\n", "acc, 128)\n"),
  "add-no-return-length": ("0x0b, acc, 256, acc, 128)\n                lok := and(lok, eq(returndatasize(), 128))\n",
                           "0x0b, acc, 256, acc, 128)\n"),
  "no-input-range-check": ("            if (uint256(publicInputs[i]) >= R) return false;\n", ""),
  "pairing-result-ignored": (PAIRING_OK, "ok := and(s, eq(returndatasize(), 32))"),
}

CARGO = lambda test: (["cargo", "test", "--release", "--test", test, "--", "--nocapture"], "nbls", {})
FORGE = (["forge", "test", "-vv"], "sol", {"NBLS_CASE": "smoke"})
SUITES = {
  "lowering": ("nbls/src/lower.rs", CARGO("opcodes"), LOWERING),
  "ceremony": ("nbls/src/ceremony.rs", CARGO("ceremony"), CEREMONY),
  "elimination": ("nbls/src/r1cs.rs", CARGO("elimination"), ELIMINATION),
  "verifier": ("sol/src/SmokeVerifier.sol", FORGE, VERIFIER),
}
rel, (cmd, cwd, extra_env), plants = SUITES[suite]
src = os.path.join(repo, rel)
orig = open(src).read()
h0 = hashlib.sha256(orig.encode()).hexdigest()
env = dict(os.environ, SKIP_DOTENV="1", **extra_env)

def run():
    p = subprocess.run(cmd, cwd=os.path.join(repo, cwd), env=env, capture_output=True, text=True)
    return p.returncode, p.stdout + p.stderr

for name, edits in plants.items():
    if isinstance(edits, tuple):
        edits = [edits]
    planted = orig
    for a, b in edits:
        assert planted.count(a) == 1, f"{name}: anchor not unique"
        planted = planted.replace(a, b)
    open(src, "w").write(planted)
    code, out = run()
    keep = [l for l in out.splitlines() if ("disagreements" in l and "cases" in l) or "WRONG" in l
            or "test result" in l or "panicked" in l or "accepted" in l or l.startswith("error")
            or l.startswith("[FAIL") or "Suite result" in l]
    print(f"== plant {name}: exit {code} ({'RED' if code != 0 else 'GREEN (plant not caught)'})")
    for l in keep[:8]:
        print("   ", l)
    open(src, "w").write(orig)
    h = hashlib.sha256(open(src).read().encode()).hexdigest()
    assert h == h0, "restore failed"
    print(f"   restored {rel} sha256 {h}")
code, out = run()
print("== after restore: exit", code, [l for l in out.splitlines() if "test result" in l or "Suite result" in l])
