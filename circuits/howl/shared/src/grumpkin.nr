//! Port: the module keeps its name and API so every caller is unchanged, but the curve is a twisted Edwards curve
//! over the BLS12-381 scalar field (CURVE below). An EmbeddedCurvePoint holds (x, y) = (Edwards y, Edwards x): the
//! field callers read as `.x` is invariant under negation, as Grumpkin's x was, and negation still flips `.y`.
use crate::policy;
use crate::sponge;
use ed::{jubjub as CURVE, Pt};
use std::embedded_curve_ops::EmbeddedCurvePoint;

fn to_pt(p: EmbeddedCurvePoint) -> Pt {
    Pt { u: p.x, v: p.y }
}
fn from_pt(p: Pt) -> EmbeddedCurvePoint {
    EmbeddedCurvePoint { x: p.u, y: p.v }
}

pub fn generator() -> EmbeddedCurvePoint {
    EmbeddedCurvePoint { x: CURVE::GEN_U, y: CURVE::GEN_V }
}

pub fn is_on_curve(p: EmbeddedCurvePoint) -> bool {
    ed::on_curve(to_pt(p), CURVE::A, CURVE::D)
}

pub fn assert_valid_point<let N: u32>(p: EmbeddedCurvePoint, msg: str<N>) {
    assert(is_on_curve(p), msg);
}

// The cofactor multiple is not the identity: rules out the small-order points a key could otherwise be.
pub fn assert_not_small_order<let N: u32>(p: EmbeddedCurvePoint, msg: str<N>) {
    let h = ed::times_cofactor(to_pt(p), CURVE::COFACTOR_DOUBLINGS, CURVE::A, CURVE::D);
    assert(h.v != 0, msg);
}

pub fn fixed_base(s: Field) -> EmbeddedCurvePoint {
    from_pt(ed::mul_fixed(s, CURVE::TABLE_U, CURVE::TABLE_V, CURVE::A, CURVE::D))
}

pub fn ecdh_x(s: Field, p: EmbeddedCurvePoint) -> Field {
    ed::mul(s, to_pt(p), CURVE::A, CURVE::D).u
}

pub fn challenge(r: EmbeddedCurvePoint, ak: EmbeddedCurvePoint, m: Field) -> Field {
    sponge::hash(0, [crate::tags::SCHNORR_DOMAIN, r.x, r.y, ak.x, ak.y, m])
}

// z*G - e*AK == R
pub fn assert_schnorr(ak: EmbeddedCurvePoint, r: EmbeddedCurvePoint, z: Field, m: Field) {
    assert_valid_point(ak, "authority key not on the curve");
    assert_valid_point(r, "signature R not on the curve");
    let e = challenge(r, ak, m);
    let zg = ed::mul_fixed(z, CURVE::TABLE_U, CURVE::TABLE_V, CURVE::A, CURVE::D);
    let eak = ed::mul(e, ed::neg(to_pt(ak)), CURVE::A, CURVE::D);
    let lhs = ed::add(zg, eak, CURVE::A, CURVE::D);
    assert((lhs.u == r.x) & (lhs.v == r.y), "spend signature invalid");
}

fn cleared(p: EmbeddedCurvePoint) -> EmbeddedCurvePoint {
    from_pt(ed::times_cofactor(to_pt(p), CURVE::COFACTOR_DOUBLINGS, CURVE::A, CURVE::D))
}

pub fn assert_in_subgroup<let N: u32>(p: EmbeddedCurvePoint, msg: str<N>) {
    assert(ed::in_subgroup(to_pt(p), CURVE::ORDER, CURVE::A, CURVE::D), msg);
}

// The compliance key the circuit uses, from the statement's two words (a preimage when CLEAR_KEY).
pub fn statement_key(p: EmbeddedCurvePoint) -> EmbeddedCurvePoint {
    assert_valid_point(p, "compliance key not on the curve");
    let k = if policy::CLEAR_KEY {
        cleared(p)
    } else {
        if policy::SUB_KEY {
            assert_in_subgroup(p, "compliance key outside the prime-order subgroup");
        }
        p
    };
    if policy::CLEAR_KEY | policy::SUB_KEY {
        assert(k.y != 0, "compliance key has small order");
    }
    k
}

// The spend authority key the circuit uses, from the witness (a preimage when CLEAR_AK).
pub fn spend_key(p: EmbeddedCurvePoint) -> EmbeddedCurvePoint {
    if policy::CLEAR_AK {
        assert_valid_point(p, "authority key preimage not on the curve");
        cleared(p)
    } else {
        if policy::SUB_AK {
            assert_in_subgroup(p, "authority key outside the prime-order subgroup");
        }
        p
    }
}

// C_mint at spend; the note already binds its invariant coordinate.
pub fn assert_mint_key(p: EmbeddedCurvePoint) {
    assert_valid_point(p, "C_mint not on the curve");
    if policy::SUB_CMINT {
        assert_in_subgroup(p, "C_mint outside the prime-order subgroup");
    }
}
