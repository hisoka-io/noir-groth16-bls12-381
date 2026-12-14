//! Twisted Edwards arithmetic for R1CS over the BLS12-381 scalar field. Points are (u, v) = (Edwards y, Edwards x).
//! Addition is the unified law (eprint 2008/013), 7 rows: complete when a is a square and d a non-square (Jubjub);
//! on Bandersnatch (a non-square) it is complete on the odd-order subgroup, so inputs must be subgroup points.
pub mod jubjub;
pub mod bandersnatch;

pub struct Pt {
    pub u: Field,
    pub v: Field,
}

unconstrained fn div(n: Field, d: Field) -> Field {
    n / d
}

pub fn identity() -> Pt {
    Pt { u: 1, v: 0 }
}

pub fn on_curve(p: Pt, a: Field, d: Field) -> bool {
    let x2 = p.v * p.v;
    let y2 = p.u * p.u;
    a * x2 + y2 == 1 + d * x2 * y2
}

pub fn add(p: Pt, q: Pt, a: Field, d: Field) -> Pt {
    let (x1, y1, x2, y2) = (p.v, p.u, q.v, q.u);
    let x1x2 = x1 * x2;
    let y1y2 = y1 * y2;
    let x1y2 = x1 * y2;
    let y1x2 = y1 * x2;
    let l = d * x1x2 * y1y2;
    std::as_witness(l);
    let xn = x1y2 + y1x2;
    let yn = y1y2 - a * x1x2;
    // Safety: both quotients are constrained right below.
    let x3 = unsafe { div(xn, 1 + l) };
    let y3 = unsafe { div(yn, 1 - l) };
    assert(x3 * (1 + l) == xn);
    assert(y3 * (1 - l) == yn);
    Pt { u: y3, v: x3 }
}

pub fn neg(p: Pt) -> Pt {
    Pt { u: p.u, v: -p.v }
}

pub fn select(b: bool, p: Pt, q: Pt) -> Pt {
    let bf = b as Field;
    Pt { u: q.u + bf * (p.u - q.u), v: q.v + bf * (p.v - q.v) }
}

/// [s]P for any Field s, most significant bit first.
pub fn mul(s: Field, p: Pt, a: Field, d: Field) -> Pt {
    let bits: [bool; 255] = s.to_be_bits();
    let mut acc = identity();
    for i in 0..255 {
        acc = add(acc, acc, a, d);
        let t = add(acc, p, a, d);
        acc = select(bits[i], t, acc);
    }
    acc
}

/// [s]G from the table [2^i]G: each bit selects a constant point (linear) and costs one addition.
pub fn mul_fixed(s: Field, tu: [Field; 255], tv: [Field; 255], a: Field, d: Field) -> Pt {
    let bits: [bool; 255] = s.to_le_bits();
    let mut acc = identity();
    for i in 0..255 {
        let b = bits[i] as Field;
        let q = Pt { u: 1 + b * (tu[i] - 1), v: b * tv[i] };
        acc = add(acc, q, a, d);
    }
    acc
}

pub fn times_cofactor(p: Pt, doublings: u32, a: Field, d: Field) -> Pt {
    let mut q = p;
    for _ in 0..doublings {
        q = add(q, q, a, d);
    }
    q
}

/// [k]P for a scalar k fixed at compile time: the bits fold away, so this costs one doubling per bit below the top bit
/// and one addition per set bit.
pub fn mul_const(k: Field, p: Pt, a: Field, d: Field) -> Pt {
    let bits: [bool; 255] = k.to_be_bits();
    let mut acc = identity();
    let mut started = false;
    for i in 0..255 {
        if started {
            acc = add(acc, acc, a, d);
        }
        if bits[i] {
            if started {
                acc = add(acc, p, a, d);
            } else {
                acc = p;
                started = true;
            }
        }
    }
    acc
}

/// [order]P is the identity. On a curve whose addition is complete only on the odd-order subgroup this stays sound:
/// the double-and-add chain for the group order never meets an exceptional pair, so an off-subgroup P either ends away
/// from the identity or has no witness.
pub fn in_subgroup(p: Pt, order: Field, a: Field, d: Field) -> bool {
    let q = mul_const(order, p, a, d);
    (q.u == 1) & (q.v == 0)
}
