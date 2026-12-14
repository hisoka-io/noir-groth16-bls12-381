"""Write Prover.toml for the ported Howl withdraw and deposit (circuits/howl), for a key owner on Jubjub.

Usage: howl_witness.py <nbls binary> <circuits/howl dir> [seed]

Curve arithmetic (keys, the Schnorr signature) is done here; every hash, owner, leaf, nullifier and challenge comes
from the Noir library itself through the wbuild circuit, so the witness follows the circuit's own definitions.
The compliance key enters the statement as the preimage [8^-1 mod n]C (the circuit clears the cofactor).
The Merkle path is random: the root is a public output, so any path gives a valid (if fictional) tree.
Every key here is a test key drawn from the seed.
"""
import json, os, random, subprocess, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from edcurves import CURVES, R, swap, add as ed_add

nbls, port = sys.argv[1], sys.argv[2]
seed = int(sys.argv[3]) if len(sys.argv) > 3 else 20261213
c = CURVES["jubjub"]
G, n, h = c["g"], c["n"], c["h"]


def mul(s, P):
    acc = (0, 1)
    for bit in bin(s)[2:]:
        acc = ed_add(c, acc, acc)
        if bit == "1":
            acc = ed_add(c, acc, P)
    return acc


rng = random.Random(seed)
ak_sk, nk, csk, k, eph, rk = (rng.randrange(1, n) for _ in range(6))
AK, C, RR = swap(mul(ak_sk, G)), swap(mul(csk, G)), swap(mul(k, G))
C_stmt = swap(mul(pow(h, -1, n), mul(csk, G)))
pt = lambda p: f'{{ x = "{hex(p[0])}", y = "{hex(p[1])}" }}'
old_value, wv, asset, old_psi, idx, bph = 1000, 250, 0x1234, rng.randrange(R), 5, rng.randrange(R)
W = os.path.join(port, "wbuild")
with open(os.path.join(W, "Prover.toml"), "w") as f:
    f.write(
        f'ak = {pt(AK)}\nnk = "{hex(nk)}"\nrecovery_scalar = "{hex(rk)}"\nc = {pt(C)}\nold_value = "{old_value}"\n'
        f'asset = "{hex(asset)}"\nold_psi = "{hex(old_psi)}"\nold_index = "{idx}"\nwithdraw_value = "{wv}"\n'
        f'change_eph = "{hex(eph)}"\nbph = "{hex(bph)}"\nr = {pt(RR)}\n')
out = subprocess.run([nbls, "execute", W], check=True, capture_output=True, text=True).stdout
ret = json.loads(out)["return"]
owner_tag, owner, old_leaf, change_psi, nf, change_leaf, e = (int(x, 16) for x in ret)
z = (k + e * ak_sk) % n


def note(value, psi, parents):
    return (f'{{ note_version = "1", asset_id = "{hex(asset)}", note_type = "0", conditions_hash = "0", '
            f'value = "{value}", owner = "{hex(owner)}", psi = "{hex(psi)}", parents = "{hex(parents)}", '
            f'c_mint_x = "{hex(C[0])}" }}')


path = [rng.randrange(1, R) for _ in range(32)]
zero_leaf = ('{ account_id = "0", version = "0", spend_commit = "0", recovery_commit = "0", pending_commit = "0", '
             'pending_eta = "0" }')
q = chr(34)
withdraw = (
    f'bound_params_hash = "{hex(bph)}"\ntime_word = "0x713fa4f000000000713fb300"\nks_root = "0"\nhook_root = "0"\n'
    f'compliance_pubkey_x = "{hex(C_stmt[0])}"\ncompliance_pubkey_y = "{hex(C_stmt[1])}"\nrecipient = "0xabcdef"\n'
    f'withdraw_value = "{wv}"\nold_note = {note(old_value, old_psi, 0)}\nak = {pt(AK)}\nnk = "{hex(nk)}"\n'
    f'owner_tag = "{hex(owner_tag)}"\n'
    f'keystore = {{ is_account = false, slot = "0", acc_secret = "0", blind = "0", leaf = {zero_leaf}, '
    f'path = [{", ".join(q + "0" + q for _ in range(20))}] }}\n'
    f'c_mint = {pt(C)}\nold_note_index = "{idx}"\n'
    f'old_note_path = [{", ".join(q + hex(p) + q for p in path)}]\n'
    f'sig_r = {pt(RR)}\nsig_z = "{hex(z)}"\nchange_note = {note(old_value - wv, change_psi, idx)}\n'
    f'change_eph = "{hex(eph)}"\nchange_blind = "0"\n')
NK = swap(mul(nk, G))
deposit = (
    f'bound_params_hash = "{hex(bph)}"\ncompliance_pubkey_x = "{hex(C_stmt[0])}"\n'
    f'compliance_pubkey_y = "{hex(C_stmt[1])}"\nnote = {note(old_value, change_psi, 0)}\n'
    f'is_account = false\nak = {pt(AK)}\nhandle = "0"\nnk_pub = {pt(NK)}\nowner_tag = "{hex(owner_tag)}"\n'
    f'eph = "{hex(eph)}"\n')
open(os.path.join(port, "withdraw", "Prover.toml"), "w").write(withdraw)
open(os.path.join(port, "deposit", "Prover.toml"), "w").write(deposit)
print(f"wrote withdraw and deposit Prover.toml (seed {seed}); nullifier {hex(nf)}")
