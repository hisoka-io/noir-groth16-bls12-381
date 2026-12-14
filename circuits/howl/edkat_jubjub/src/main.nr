use ed::{Pt, jubjub as C};
fn main(s: Field, pu: Field, pv: Field, want_u: Field, want_v: Field) -> pub Field {
    let g = Pt { u: C::GEN_U, v: C::GEN_V };
    let p = Pt { u: pu, v: pv };
    assert(ed::on_curve(p, C::A, C::D));
    let q1 = ed::mul(s, p, C::A, C::D);
    assert((q1.u == want_u) & (q1.v == want_v));
    let q2 = ed::mul_fixed(s, C::TABLE_U, C::TABLE_V, C::A, C::D);
    let q3 = ed::mul(s, g, C::A, C::D);
    assert((q2.u == q3.u) & (q2.v == q3.v));
    let o = ed::mul_fixed(C::ORDER, C::TABLE_U, C::TABLE_V, C::A, C::D);
    assert((o.u == 1) & (o.v == 0));
    let h = ed::times_cofactor(p, C::COFACTOR_DOUBLINGS, C::A, C::D);
    h.u
}
