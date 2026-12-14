use crate::grumpkin;
use crate::sponge;
use crate::tags;
use std::embedded_curve_ops::EmbeddedCurvePoint;

// The typed owner slot holds one of two kinds, which no public value tells apart. A key owner commits to its signing
// key; an account owner commits to a keystore account through a blinded handle, and the account's keystore leaf names
// the signing key, so the key rotates while the owner stays. The third word is the owner tag: the address's recovery
// word R = H_RECOVERY([rk, payout]) for a key owner, W = H_OWNER_AUTHORITY([AK_d.x, AK_d.y, R]) for an account owner,
// both computed outside the circuit. A key owner commits to AK.x only: AK and -AK name one owner, and a signature
// under -AK needs -ask, which only the holder of ask can produce.
pub fn owner(ak: EmbeddedCurvePoint, nk_x: Field, owner_tag: Field) -> Field {
    sponge::hash(tags::OWNER, [ak.x, nk_x, owner_tag])
}

pub fn handle(account_id: Field, blind: Field) -> Field {
    sponge::hash(tags::HANDLE, [account_id, blind])
}

pub fn account_owner(handle: Field, nk_x: Field, owner_tag: Field) -> Field {
    sponge::hash(tags::OWNER_ACCOUNT, [handle, nk_x, owner_tag])
}

// The owner of an address: a key address carries AK, an account address its handle; both carry NK.x. Equal to
// owner() or account_owner(), computed with one permutation. A zero tag is refused: a key owner without its recovery
// word could never use the hash exit. For an account owner the tag is W, which is non-zero even when R is zero, so the
// wallet and NoteLib refuse a zero R before hashing W.
pub fn address_owner(
    is_account: bool,
    ak: EmbeddedCurvePoint,
    handle: Field,
    nk_x: Field,
    owner_tag: Field,
) -> Field {
    if !is_account {
        grumpkin::assert_valid_point(ak, "address authority key not on Grumpkin");
    }
    assert(owner_tag != 0, "owner tag must be non-zero");
    sponge::hash_3_or_3(
        is_account,
        tags::OWNER,
        [ak.x, nk_x, owner_tag],
        tags::OWNER_ACCOUNT,
        [handle, nk_x, owner_tag],
    )
}

pub fn psi(cek: Field) -> Field {
    sponge::hash(tags::PSI, [cek])
}

// nf = H_NF([(nk * C_mint).x, psi, leaf_index]). The caller has validated c_mint and bound it to the leaf.
// Pending outside cryptographer review: soundness, one nullifier per note under key rotation, what NK reveals.
pub fn nullifier(
    nk: Field,
    c_mint: EmbeddedCurvePoint,
    note_psi: Field,
    leaf_index: Field,
) -> Field {
    nullifier_from_shared(grumpkin::ecdh_x(nk, c_mint), note_psi, leaf_index)
}

// shared_x = (nk * C_mint).x = (c * NK).x.
pub fn nullifier_from_shared(shared_x: Field, note_psi: Field, leaf_index: Field) -> Field {
    sponge::hash(tags::NF, [shared_x, note_psi, leaf_index])
}

// Compliance side of the same value: (c * NK).x == (nk * C).x.
pub fn nullifier_from_compliance(
    c: Field,
    nk_x: Field,
    nk_y: Field,
    note_psi: Field,
    leaf_index: Field,
) -> Field {
    let nk_pub = EmbeddedCurvePoint { x: nk_x, y: nk_y };
    nullifier_from_shared(grumpkin::ecdh_x(c, nk_pub), note_psi, leaf_index)
}

// Derives NK in circuit and returns (owner, NK.x): nk is never a free witness beside a free NK.
pub fn owner_of(ak: EmbeddedCurvePoint, nk: Field, owner_tag: Field) -> (Field, Field) {
    assert(nk != 0, "nullifier key must be non-zero");
    grumpkin::assert_valid_point(ak, "authority key not on Grumpkin");
    let nk_pub = grumpkin::fixed_base(nk);
    (owner(ak, nk_pub.x, owner_tag), nk_pub.x)
}

global Q_MINUS_P: Field = 147946756881789318990833708069417712966;




// The recovery word of the known answers: R = H_RECOVERY([rk, payout]) with rk 0x7e5c0e and payout 0, and the
// account form's W = H_OWNER_AUTHORITY([AK_d.x, AK_d.y, R]) with AK_d = 3G. Circuits never compute either; the same
// R and W are pinned in wallets note.test.ts and evm note-lib.test.ts.
global KAT_RK: Field = 0x7e5c0e;
global KAT_TAG: Field = 0x221b8757ee2cae023850ade2621e292302adc3a68359d1db9487eee6ae6838bc;
global KAT_AUTHORITY: Field = 0x10202cc6c4e6b6240ef63455d7190343c0d178c9476085f14d3607afbc433855;


// AK = G, nk = 8 and the owner tag R above: the same owner and NK.x are pinned in wallets note.test.ts and evm
// note-lib.test.ts.

// The key owner commits to AK.x only: AK and -AK give one owner, and a different tag gives a different owner.



// nk = 8, C = 0x0c0ffee * G, psi 0x0a11ce, leaf index 1: the withdraw fixture's input. The same shared x and
// nullifier are pinned in wallets note.test.ts and evm note-lib.test.ts.




// An account owner of the circuit fixtures: account (slot 777, secret 0x0a11ce5ec2e7), blind 0x0b11d, address scalar
// 42 (base 19 plus tweak 23), owner tag W above. The same handle and owner are pinned in wallets keystore.test.ts and
// evm note-lib.test.ts.

// address_owner computes either kind with one permutation and returns exactly the owner_known_answer and
// account_owner_known_answer values.

// An account address carries no AK, so the account form never checks one.

// The two owner kinds never collide on the same words: their tags differ.
