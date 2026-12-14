"""Port Howl's withdraw and deposit circuits (hisoka-io/darkpool, packages/circuits) to the BLS12-381 scalar field.

Usage: port-howl.py <howl packages/circuits dir> <out dir>      (out dir: circuits/howl in this repo)

Every change is mechanical and listed here; circuits/howl/PORT.md explains why:
 1. Noir tests are stripped (`#[test]` functions, `mod tests;`, the vendored BN254 Poseidon import).
 2. shared/src/sponge.nr: the Poseidon2 permutation black box (BN254 only) becomes p2bls::permutation, a Noir
    Poseidon2 with the HorizenLabs BLS12-381 t=4 instance.
 3. shared/src/grumpkin.nr is replaced by port-files/grumpkin.nr: the same API over Jubjub (twisted Edwards on
    BLS12-381 Fr), points stored as (Edwards y, Edwards x); shared/src/policy.nr is added (cofactor-cleared key).
 4. shared/src/spend.nr: the authority key also gets a not-small-order check; C_mint goes through assert_mint_key.
 5. withdraw and deposit main.nr: the compliance key from the statement goes through grumpkin::statement_key
    (cofactor clearing); messages naming Grumpkin name the curve generically.
 6. shared/src/lib.nr: the LeanIMT node hash Poseidon2::hash([l, r, level], 3) (vendored BN254 library) becomes
    sponge::hash(0, [l, r, level]), which Howl's own tests pin as the same function (tag 0 is plain Poseidon2).
 7. Nargo.toml files: dependencies point at the port's libraries (lib/p2bls, lib/ed) instead of vendor/poseidon.
"""
import pathlib, re, shutil, sys

src = pathlib.Path(sys.argv[1])
out = pathlib.Path(sys.argv[2])
here = pathlib.Path(__file__).resolve().parent.parent / "circuits" / "howl" / "port-files"


def strip_tests(text):
    res, lines, i = [], text.split("\n"), 0
    while i < len(lines):
        ln = lines[i]
        if re.match(r"\s*#\[test", ln):
            i += 1
            while i < len(lines) and re.match(r"\s*#\[", lines[i]):
                i += 1
            depth, started = 0, False
            while i < len(lines):
                depth += lines[i].count("{") - lines[i].count("}")
                started = started or "{" in lines[i]
                i += 1
                if started and depth == 0:
                    break
            continue
        if re.match(r"\s*mod tests;\s*$", ln) or re.match(r"\s*use poseidon::", ln):
            i += 1
            continue
        res.append(ln)
        i += 1
    return "\n".join(res)


def replace_once(text, a, b, where):
    assert text.count(a) == 1, f"{where}: expected exactly one occurrence of {a!r}"
    return text.replace(a, b)


shared_out = out / "shared"
if shared_out.exists():
    shutil.rmtree(shared_out)
(shared_out / "src").mkdir(parents=True)
for f in sorted((src / "shared" / "src").rglob("*.nr")):
    rel = f.relative_to(src / "shared" / "src")
    if rel.name == "tests.nr":
        continue
    text = strip_tests(f.read_text())
    if rel.as_posix() == "sponge.nr":
        text = replace_once(text, "use std::hash::poseidon2_permutation;",
                            "use p2bls::permutation as poseidon2_permutation;", "sponge.nr")
    if rel.as_posix() == "spend.nr":
        text = replace_once(text, '    grumpkin::assert_valid_point(ak, "authority key not on Grumpkin");',
                            '    grumpkin::assert_valid_point(ak, "authority key not on the curve");\n'
                            '    grumpkin::assert_not_small_order(ak, "authority key has small order");', "spend.nr")
        text = replace_once(text, '    grumpkin::assert_valid_point(c_mint, "C_mint not on Grumpkin");',
                            "    grumpkin::assert_mint_key(c_mint);", "spend.nr")
    if rel.as_posix() == "lib.nr":
        text = replace_once(text, "pub mod grumpkin;", "pub mod grumpkin;\npub mod policy;", "lib.nr")
        text = replace_once(text, "current = Poseidon2::hash([left, right, i as Field], 3);",
                            "current = crate::sponge::hash(0, [left, right, i as Field]);", "lib.nr")
    if rel.as_posix() == "grumpkin.nr":
        text = (here / "grumpkin.nr").read_text()
    dest = shared_out / "src" / rel
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(text)
shutil.copy(here / "policy.nr", shared_out / "src" / "policy.nr")
(shared_out / "Nargo.toml").write_text(
    '[package]\nname = "shared"\ntype = "lib"\nauthors = ["hisoka-io"]\nlicense = "Apache-2.0"\n\n'
    '[dependencies]\np2bls = { path = "../lib/p2bls" }\ned = { path = "../lib/ed" }\n')

for circuit in ("withdraw", "deposit"):
    d = out / circuit
    (d / "src").mkdir(parents=True, exist_ok=True)
    text = strip_tests((src / "standard" / circuit / "src" / "main.nr").read_text())
    old = ("    let compliance_pk = EmbeddedCurvePoint { x: compliance_pubkey_x, y: compliance_pubkey_y };\n"
           '    grumpkin::assert_valid_point(compliance_pk, "compliance key not on Grumpkin");')
    new = ("    let compliance_pk =\n"
           "        grumpkin::statement_key(EmbeddedCurvePoint { x: compliance_pubkey_x, y: compliance_pubkey_y });")
    text = replace_once(text, old, new, f"{circuit}/main.nr")
    text = text.replace('"nullifier key not on Grumpkin"', '"nullifier key not on the curve"')
    assert "Grumpkin" not in text, f"{circuit}: a Grumpkin reference is left"
    (d / "src" / "main.nr").write_text(text.lstrip("\n"))
    (d / "Nargo.toml").write_text(
        f'[package]\nname = "{circuit}"\ntype = "bin"\nauthors = ["hisoka-io"]\nlicense = "Apache-2.0"\n\n'
        '[dependencies]\nshared = { path = "../shared" }\n')
print(f"ported shared, withdraw, deposit into {out}")
