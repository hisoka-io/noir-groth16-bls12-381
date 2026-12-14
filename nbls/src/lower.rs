//! ACIR to R1CS lowering over the BLS12-381 scalar field.
//!
//! Each supported opcode has one rule, and each rule is meant to be satisfiable (for some assignment of the auxiliary
//! variables it adds) exactly when ACVM's `validate_witness` accepts the opcode on the same ACIR witness values:
//!
//! - `AssertZero` with k product terms: one product row per term when k > 1, then one row for the sum
//!   (k = 1 folds the product and the sum into one row, k = 0 is one linear row).
//! - `RANGE` n bits, n <= 254: n booleanity rows plus a recomposition row (n = 1 is one booleanity row). n >= 255 is
//!   vacuous on this field (every element has at most 255 bits) and adds no row.
//! - `AND` / `XOR` n bits, n <= 254: both inputs decomposed as above, n bit products, one output row.
//! - `MemoryInit` / `MemoryOp` on a `Memory` block: the block is a vector of linear combinations. Each access uses an
//!   equality selector s_j = [index == j] (booleanity per j, sum s_j = 1, sum j s_j = index). A read adds
//!   value = sum s_j m_j; a write replaces m_j by m_j + s_j (value - m_j).
//! - `BrilligCall`: unconstrained hint, no row (ACVM's validator also ignores it).
//!
//! Every other opcode, call data and return data blocks, multi-function programs and wider bit sizes fail closed
//! with an error naming the opcode.

use crate::r1cs::{Lin, R1cs};
use acvm::FieldElement;
use acvm::acir::AcirField;
use acvm::acir::circuit::opcodes::{BlackBoxFuncCall, BlockType, FunctionInput, MemOpKind};
use acvm::acir::circuit::{Circuit, Opcode};
use acvm::acir::native_types::{Expression, Witness, WitnessMap};
use ark_bls12_381::Fr;
use ark_ff::{AdditiveGroup, BigInteger, PrimeField, Zero};
use std::collections::{BTreeMap, BTreeSet};

/// Largest bit width whose binary decomposition is unique modulo the BLS12-381 scalar modulus (2^254 < r < 2^255).
pub const MAX_DECOMPOSE_BITS: u32 = 254;
/// Bit widths at or above this are vacuous range checks on this field.
pub const FIELD_BITS: u32 = 255;

#[derive(Debug, Clone, PartialEq)]
pub enum LowerError {
    Unsupported { opcode_index: usize, what: String },
    MissingWitness { opcode_index: usize, witness: u32 },
    MemoryBeforeInit { opcode_index: usize, block: u32 },
}

impl std::fmt::Display for LowerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LowerError::Unsupported { opcode_index, what } => {
                write!(f, "opcode {opcode_index} is not lowered (fails closed): {what}")
            }
            LowerError::MissingWitness { opcode_index, witness } => {
                write!(f, "opcode {opcode_index} reads witness w{witness}, which has no value")
            }
            LowerError::MemoryBeforeInit { opcode_index, block } => {
                write!(f, "opcode {opcode_index} accesses memory block {block} before its MemoryInit")
            }
        }
    }
}

impl std::error::Error for LowerError {}

pub fn to_fr(f: &FieldElement) -> Fr {
    Fr::from_be_bytes_mod_order(&f.to_be_bytes())
}

/// Per opcode kind: number of opcodes and number of R1CS rows they produced.
pub type Counts = BTreeMap<String, (usize, usize)>;

pub struct Lowered {
    pub r1cs: R1cs,
    pub counts: Counts,
    /// ACIR witness index -> R1CS variable.
    pub var_of: BTreeMap<u32, usize>,
}

struct Ctx<'a> {
    r: R1cs,
    var_of: BTreeMap<u32, usize>,
    opcode_index: usize,
    _circuit: &'a Circuit<FieldElement>,
}

impl Ctx<'_> {
    fn w(&self, w: Witness) -> Result<usize, LowerError> {
        self.var_of
            .get(&w.0)
            .copied()
            .ok_or(LowerError::MissingWitness { opcode_index: self.opcode_index, witness: w.0 })
    }
    fn input(&self, i: &FunctionInput<FieldElement>) -> Result<Lin, LowerError> {
        Ok(match i {
            FunctionInput::Constant(c) => Lin::constant(to_fr(c)),
            FunctionInput::Witness(w) => Lin::var(self.w(*w)?),
        })
    }
    fn expr(&mut self, e: &Expression<FieldElement>) -> Result<Lin, LowerError> {
        // Products become fresh variables; used for Brillig-free expression contexts only.
        let mut out = Lin {
            terms: e.linear_combinations.iter().map(|(k, w)| Ok((to_fr(k), self.w(*w)?))).collect::<Result<_, _>>()?,
            constant: to_fr(&e.q_c),
        };
        for (k, a, b) in &e.mul_terms {
            let (ia, ib) = (self.w(*a)?, self.w(*b)?);
            let t = self.r.new_var(self.r.values[ia] * self.r.values[ib]);
            self.r.push(Lin::var(ia), Lin::var(ib), Lin::var(t));
            out.terms.push((to_fr(k), t));
        }
        Ok(out)
    }
    fn boolean(&mut self, v: Fr) -> usize {
        let b = self.r.new_var(v);
        // b * (b - 1) = 0
        self.r.push(Lin::var(b), Lin { terms: vec![(Fr::from(1u64), b)], constant: -Fr::from(1u64) }, Lin::zero());
        b
    }
    /// n boolean variables b_i with sum 2^i b_i == x (n <= MAX_DECOMPOSE_BITS). The honest bits are the low n bits
    /// of x's canonical value; when x does not fit, the recomposition row is violated.
    fn decompose(&mut self, x: &Lin, n: u32) -> Vec<usize> {
        debug_assert!(n <= MAX_DECOMPOSE_BITS);
        let xv = x.eval(&self.r.values).into_bigint();
        let mut bits = Vec::with_capacity(n as usize);
        let mut recomposed = Lin::zero();
        let mut pow = Fr::from(1u64);
        for i in 0..n {
            let b = self.boolean(Fr::from(xv.get_bit(i as usize) as u64));
            recomposed.terms.push((pow, b));
            pow.double_in_place();
            bits.push(b);
        }
        self.r.push(recomposed, Lin::one(), x.clone());
        bits
    }
    /// Equality selectors for `index` over a block of `len` cells: s_j boolean, sum s_j = 1, sum j s_j = index.
    fn selectors(&mut self, index: usize, len: usize) -> Vec<usize> {
        let iv = self.r.values[index];
        let mut sum_s = Lin::zero();
        let mut sum_js = Lin::zero();
        let mut sel = Vec::with_capacity(len);
        for j in 0..len {
            let s = self.boolean(Fr::from((iv == Fr::from(j as u64)) as u64));
            sum_s.terms.push((Fr::from(1u64), s));
            sum_js.terms.push((Fr::from(j as u64), s));
            sel.push(s);
        }
        self.r.push(sum_s, Lin::one(), Lin::one());
        self.r.push(sum_js, Lin::one(), Lin::var(index));
        sel
    }
    fn unsupported(&self, what: impl Into<String>) -> LowerError {
        LowerError::Unsupported { opcode_index: self.opcode_index, what: what.into() }
    }
}

/// Why `op` is outside the supported set, or None when a lowering rule exists for it.
pub fn unsupported_reason(op: &Opcode<FieldElement>) -> Option<String> {
    match op {
        Opcode::AssertZero(_) | Opcode::BrilligCall { .. } | Opcode::MemoryOp { .. } => None,
        Opcode::BlackBoxFuncCall(BlackBoxFuncCall::RANGE { .. }) => None,
        Opcode::BlackBoxFuncCall(BlackBoxFuncCall::AND { num_bits, .. } | BlackBoxFuncCall::XOR { num_bits, .. }) => {
            if *num_bits == 0 || *num_bits > MAX_DECOMPOSE_BITS {
                Some(format!("{} on {num_bits} bits", if matches!(op, Opcode::BlackBoxFuncCall(BlackBoxFuncCall::AND { .. })) { "AND" } else { "XOR" }))
            } else {
                None
            }
        }
        Opcode::MemoryInit { block_type, .. } => {
            (*block_type != BlockType::Memory).then(|| format!("MemoryInit with block type {block_type:?}"))
        }
        Opcode::BlackBoxFuncCall(other) => Some(format!("black box {}", other.name())),
        Opcode::Call { .. } => Some("Call (multi-function ACIR program)".into()),
    }
}

/// Public inputs of the R1CS: the circuit's public parameters then its return values, by ascending witness index.
pub fn public_witnesses(circuit: &Circuit<FieldElement>) -> Vec<u32> {
    let mut public: BTreeSet<u32> = circuit.public_parameters.0.iter().map(|w| w.0).collect();
    public.extend(circuit.return_values.0.iter().map(|w| w.0));
    public.into_iter().collect()
}

/// Lower `circuit` with `witness` as the assignment of its ACIR witnesses. Auxiliary variables get the values an
/// honest prover would compute from `witness`; the R1CS is satisfied by that assignment exactly when `witness`
/// satisfies the circuit (see the module docs for the per-rule argument and the tests for the evidence).
pub fn lower(circuit: &Circuit<FieldElement>, witness: &WitnessMap<FieldElement>) -> Result<Lowered, LowerError> {
    let mut ctx = Ctx { r: R1cs::default(), var_of: BTreeMap::new(), opcode_index: 0, _circuit: circuit };
    let public = public_witnesses(circuit);
    for w in &public {
        let v = witness
            .get(&Witness(*w))
            .map(to_fr)
            .ok_or(LowerError::MissingWitness { opcode_index: usize::MAX, witness: *w })?;
        let id = ctx.r.new_var(v);
        ctx.var_of.insert(*w, id);
    }
    ctx.r.num_public = public.len();
    for (w, v) in witness.clone().into_iter() {
        if !ctx.var_of.contains_key(&w.0) {
            let id = ctx.r.new_var(to_fr(&v));
            ctx.var_of.insert(w.0, id);
        }
    }
    let mut counts: Counts = BTreeMap::new();
    let mut blocks: BTreeMap<u32, Vec<Lin>> = BTreeMap::new();
    for (idx, op) in circuit.opcodes.iter().enumerate() {
        ctx.opcode_index = idx;
        if let Some(what) = unsupported_reason(op) {
            return Err(ctx.unsupported(what));
        }
        let before = ctx.r.rows.len();
        let kind: String = match op {
            Opcode::AssertZero(e) => {
                if e.mul_terms.len() == 1 {
                    let (k, a, b) = &e.mul_terms[0];
                    let (ia, ib) = (ctx.w(*a)?, ctx.w(*b)?);
                    let lin = Lin {
                        terms: e
                            .linear_combinations
                            .iter()
                            .map(|(k, w)| Ok((to_fr(k), ctx.w(*w)?)))
                            .collect::<Result<_, LowerError>>()?,
                        constant: to_fr(&e.q_c),
                    };
                    // (k a) * b = -(linear part)
                    ctx.r.push(
                        Lin { terms: vec![(to_fr(k), ia)], constant: Fr::zero() },
                        Lin::var(ib),
                        lin.scaled(-Fr::from(1u64)),
                    );
                } else {
                    let sum = ctx.expr(e)?;
                    ctx.r.push(sum, Lin::one(), Lin::zero());
                }
                "assert_zero".into()
            }
            Opcode::BlackBoxFuncCall(BlackBoxFuncCall::RANGE { input, num_bits }) => {
                let x = ctx.input(input)?;
                if *num_bits >= FIELD_BITS {
                    // vacuous on this field
                } else if *num_bits == 1 {
                    ctx.r.push(x.clone(), x.minus(&Lin::one()), Lin::zero());
                } else if *num_bits == 0 {
                    ctx.r.push(x, Lin::one(), Lin::zero());
                } else {
                    ctx.decompose(&x, *num_bits);
                }
                format!("range{num_bits}")
            }
            Opcode::BlackBoxFuncCall(call @ (BlackBoxFuncCall::AND { .. } | BlackBoxFuncCall::XOR { .. })) => {
                let (lhs, rhs, num_bits, output, is_and) = match call {
                    BlackBoxFuncCall::AND { lhs, rhs, num_bits, output } => (lhs, rhs, *num_bits, output, true),
                    BlackBoxFuncCall::XOR { lhs, rhs, num_bits, output } => (lhs, rhs, *num_bits, output, false),
                    _ => unreachable!(),
                };
                let (xa, xb) = (ctx.input(lhs)?, ctx.input(rhs)?);
                let ba = ctx.decompose(&xa, num_bits);
                let bb = ctx.decompose(&xb, num_bits);
                let mut out = Lin::zero();
                let mut pow = Fr::from(1u64);
                for i in 0..num_bits as usize {
                    let p = ctx.r.new_var(ctx.r.values[ba[i]] * ctx.r.values[bb[i]]);
                    ctx.r.push(Lin::var(ba[i]), Lin::var(bb[i]), Lin::var(p));
                    if is_and {
                        out.terms.push((pow, p));
                    } else {
                        // a xor b = a + b - 2ab
                        out.terms.push((pow, ba[i]));
                        out.terms.push((pow, bb[i]));
                        out.terms.push((-pow.double(), p));
                    }
                    pow.double_in_place();
                }
                let o = ctx.w(*output)?;
                ctx.r.push(out, Lin::one(), Lin::var(o));
                (if is_and { "and" } else { "xor" }).into()
            }
            Opcode::MemoryInit { block_id, init, .. } => {
                if blocks.contains_key(&block_id.as_u32()) {
                    return Err(ctx.unsupported(format!("second MemoryInit of block {}", block_id.as_u32())));
                }
                let cells = init.iter().map(|w| Ok(Lin::var(ctx.w(*w)?))).collect::<Result<Vec<_>, LowerError>>()?;
                blocks.insert(block_id.as_u32(), cells);
                "memory_init".into()
            }
            Opcode::MemoryOp { block_id, op } => {
                let block = blocks
                    .get(&block_id.as_u32())
                    .cloned()
                    .ok_or(LowerError::MemoryBeforeInit { opcode_index: idx, block: block_id.as_u32() })?;
                let index = ctx.w(op.index)?;
                let value = ctx.w(op.value)?;
                let sel = ctx.selectors(index, block.len());
                match op.operation {
                    MemOpKind::Read => {
                        // value = sum s_j m_j
                        let mut acc = Lin::zero();
                        for (s, m) in sel.iter().zip(&block) {
                            let p = ctx.r.new_var(ctx.r.values[*s] * m.eval(&ctx.r.values));
                            ctx.r.push(Lin::var(*s), m.clone(), Lin::var(p));
                            acc.terms.push((Fr::from(1u64), p));
                        }
                        ctx.r.push(acc, Lin::one(), Lin::var(value));
                        "memory_read".into()
                    }
                    MemOpKind::Write => {
                        // m_j' = m_j + s_j (value - m_j)
                        let mut next = Vec::with_capacity(block.len());
                        for (s, m) in sel.iter().zip(&block) {
                            let diff = Lin::var(value).minus(m);
                            let p = ctx.r.new_var(ctx.r.values[*s] * diff.eval(&ctx.r.values));
                            ctx.r.push(Lin::var(*s), diff, Lin::var(p));
                            next.push(m.plus(&Lin::var(p)).normalized());
                        }
                        blocks.insert(block_id.as_u32(), next);
                        "memory_write".into()
                    }
                }
            }
            Opcode::BrilligCall { .. } => "brillig_call".into(),
            Opcode::BlackBoxFuncCall(_) | Opcode::Call { .. } => unreachable!("rejected by unsupported_reason"),
        };
        let e = counts.entry(kind).or_default();
        e.0 += 1;
        e.1 += ctx.r.rows.len() - before;
    }
    Ok(Lowered { r1cs: ctx.r, counts, var_of: ctx.var_of })
}

/// Total rows produced per opcode family, for reports.
pub fn summarize(counts: &Counts) -> Vec<(String, usize, usize)> {
    counts.iter().map(|(k, (n, rows))| (k.clone(), *n, *rows)).collect()
}

