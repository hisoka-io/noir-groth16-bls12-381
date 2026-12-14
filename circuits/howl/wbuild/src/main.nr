// Witness builder for the ported withdraw and deposit: runs the same library code the circuits run, for a key owner,
// and returns the derived values scripts/howl_witness.py writes into their Prover.toml files.
use shared::{grumpkin, keys, message, sponge, tags};
use shared::note::{Note, NOTE_VERSION, pack_parents};
use std::embedded_curve_ops::EmbeddedCurvePoint;

fn main(
    ak: EmbeddedCurvePoint,
    nk: Field,
    recovery_scalar: Field,
    c: EmbeddedCurvePoint,
    old_value: u128,
    asset: Field,
    old_psi: Field,
    old_index: Field,
    withdraw_value: u128,
    change_eph: Field,
    bph: Field,
    r: EmbeddedCurvePoint,
) -> pub (Field, Field, Field, Field, Field, Field, Field) {
    let owner_tag = sponge::hash(tags::RECOVERY, [recovery_scalar, 0]);
    let nk_pub = grumpkin::fixed_base(nk);
    let owner = keys::owner(ak, nk_pub.x, owner_tag);
    let old_note = Note {
        note_version: NOTE_VERSION,
        asset_id: asset,
        note_type: 0,
        conditions_hash: 0,
        value: old_value,
        owner,
        psi: old_psi,
        parents: 0,
        c_mint_x: c.x,
    };
    let nf = keys::nullifier(nk, c, old_psi, old_index);
    let change_psi = keys::psi(grumpkin::ecdh_x(change_eph, c));
    let change = Note {
        note_version: NOTE_VERSION,
        asset_id: asset,
        note_type: 0,
        conditions_hash: 0,
        value: old_value - withdraw_value,
        owner,
        psi: change_psi,
        parents: pack_parents(old_index, 0),
        c_mint_x: c.x,
    };
    let m = message::withdraw(nf, change.leaf(), withdraw_value, asset, bph);
    let e = grumpkin::challenge(r, ak, m);
    (owner_tag, owner, old_note.leaf(), change_psi, nf, change.leaf(), e)
}
