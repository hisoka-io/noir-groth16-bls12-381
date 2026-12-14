//! Differential tests of the lowering against ACVM's own witness checker (`validate_witness`).
//!
//! For an ACIR circuit C and an assignment W of its witnesses, three verdicts are compared:
//! - `acvm`: ACVM's `validate_witness(C, W)` accepts;
//! - `honest`: the R1CS from `lower(C, W)` is satisfied by the auxiliary values the lowering computes from W;
//! - `exists`: some assignment of the auxiliary variables satisfies the R1CS with W fixed. It is decided by an
//!   exhaustive search: every auxiliary variable is either boolean-forced (it has a row b * (b - 1) = 0) and is
//!   enumerated, or is fixed by a product row A * B = t once A and B are known. A variable of neither kind makes the
//!   search refuse to answer, so a "no" is a proof that no auxiliary assignment exists.
//!
//! The lowering is faithful on a case when acvm == honest == exists (exists only on cases small enough to search).

use crate::lower::{LowerError, Lowered, lower, to_fr};
use crate::r1cs::Lin;
use acvm::FieldElement;
use acvm::acir::AcirField;
use acvm::acir::circuit::opcodes::{
    AcirFunctionId, BlackBoxFuncCall, BlockId, BlockType, FunctionInput, MemOp, MemOpKind,
};
use acvm::acir::circuit::{Circuit, Opcode, brillig::BrilligFunctionId};
use acvm::acir::native_types::{Expression, Witness, WitnessMap};
use acvm::blackbox_solver::StubbedBlackBoxSolver;
use ark_bls12_381::Fr;
use ark_ff::{BigInteger, PrimeField, UniformRand, Zero};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_SEARCH_BOOLEANS: usize = 18;

pub fn fe(x: &Fr) -> FieldElement {
    FieldElement::from_be_bytes_reduce(&x.into_bigint().to_bytes_be())
}

pub fn acvm_accepts(c: &Circuit<FieldElement>, w: &WitnessMap<FieldElement>) -> bool {
    acvm::compiler::validator::validate_witness(&StubbedBlackBoxSolver, w, c).is_ok()
}

fn is_boolean_row(a: &Lin, b: &Lin, c: &Lin) -> Option<usize> {
    let one = Fr::from(1u64);
    if a.terms.len() == 1 && a.constant.is_zero() && a.terms[0].0 == one && c.terms.is_empty() && c.constant.is_zero()
    {
        let v = a.terms[0].1;
        if b.terms.len() == 1 && b.terms[0] == (one, v) && b.constant == -one {
            return Some(v);
        }
    }
    None
}

/// Decide whether some assignment of the auxiliary variables satisfies the lowered R1CS, the ACIR witnesses fixed.
pub fn exists_aux(l: &Lowered) -> Result<bool, String> {
    let r = &l.r1cs;
    let fixed: BTreeSet<usize> = l.var_of.values().copied().collect();
    let aux: Vec<usize> = (0..r.values.len()).filter(|v| !fixed.contains(v)).collect();
    let mut booleans: Vec<usize> = Vec::new();
    for row in &r.rows {
        if let Some(v) = is_boolean_row(&row.a, &row.b, &row.c) {
            if !fixed.contains(&v) && !booleans.contains(&v) {
                booleans.push(v);
            }
        }
    }
    if booleans.len() > MAX_SEARCH_BOOLEANS {
        return Err(format!("{} boolean auxiliaries exceed the search limit", booleans.len()));
    }
    let derived: Vec<usize> = aux.iter().copied().filter(|v| !booleans.contains(v)).collect();
    for mask in 0u64..(1u64 << booleans.len()) {
        let mut vals = r.values.clone();
        for (i, b) in booleans.iter().enumerate() {
            vals[*b] = Fr::from((mask >> i) & 1);
        }
        let mut unknown: BTreeSet<usize> = derived.iter().copied().collect();
        loop {
            let mut progress = false;
            for row in &r.rows {
                if row.c.terms.len() == 1 && row.c.constant.is_zero() && row.c.terms[0].0 == Fr::from(1u64) {
                    let t = row.c.terms[0].1;
                    let known = |l: &Lin| l.terms.iter().all(|(_, id)| !unknown.contains(id));
                    if unknown.contains(&t) && known(&row.a) && known(&row.b) {
                        vals[t] = row.a.eval(&vals) * row.b.eval(&vals);
                        unknown.remove(&t);
                        progress = true;
                    }
                }
            }
            if !progress {
                break;
            }
        }
        if !unknown.is_empty() {
            return Err(format!("{} auxiliaries are neither boolean nor fixed by a product row", unknown.len()));
        }
        if r.rows.iter().all(|row| row.holds(&vals)) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[derive(Default, Debug, Clone)]
pub struct Tally {
    pub cases: usize,
    pub acvm_accept: usize,
    pub honest_agree: usize,
    pub searched: usize,
    pub exists_agree: usize,
    pub disagreements: Vec<String>,
}

impl Tally {
    fn record(&mut self, family: &str, c: &Circuit<FieldElement>, w: &WitnessMap<FieldElement>, search: bool) {
        self.cases += 1;
        let acvm = acvm_accepts(c, w);
        self.acvm_accept += acvm as usize;
        let lowered = match lower(c, w) {
            Ok(l) => l,
            Err(e) => {
                self.disagreements.push(format!("{family}: lowering failed on a supported opcode: {e}"));
                return;
            }
        };
        let honest = lowered.r1cs.is_satisfied();
        if honest == acvm {
            self.honest_agree += 1;
        } else {
            self.disagreements.push(format!("{family}: acvm {acvm} honest {honest} on {w:?}"));
        }
        if search {
            match exists_aux(&lowered) {
                Ok(ex) => {
                    self.searched += 1;
                    if ex == acvm {
                        self.exists_agree += 1;
                    } else {
                        self.disagreements.push(format!("{family}: acvm {acvm} exists {ex} on {w:?}"));
                    }
                }
                Err(e) => self.disagreements.push(format!("{family}: search refused: {e}")),
            }
        }
    }
}

fn eval_expr(e: &Expression<FieldElement>, vals: &[FieldElement]) -> FieldElement {
    let v = |w: &Witness| vals[w.0 as usize];
    let mut acc = e.q_c;
    for (k, a, b) in &e.mul_terms {
        acc += *k * v(a) * v(b);
    }
    for (k, w) in &e.linear_combinations {
        acc += *k * v(w);
    }
    acc
}

fn circuit(opcodes: Vec<Opcode<FieldElement>>) -> Circuit<FieldElement> {
    Circuit { opcodes, ..Default::default() }
}

fn wmap(vals: &[FieldElement]) -> WitnessMap<FieldElement> {
    let mut m = WitnessMap::new();
    for (i, v) in vals.iter().enumerate() {
        m.insert(Witness(i as u32), *v);
    }
    m
}

fn rand_fe(rng: &mut StdRng) -> FieldElement {
    fe(&Fr::rand(rng))
}

fn pow2(n: u32) -> Fr {
    Fr::from(2u64).pow([n as u64])
}

use ark_ff::Field;

/// Values around the edges of an n-bit range plus random ones.
fn edge_values(n: u32, rng: &mut StdRng) -> Vec<FieldElement> {
    let p = pow2(n.min(254));
    let mut v: Vec<Fr> = vec![Fr::zero(), Fr::from(1u64), p - Fr::from(1u64), p, p + Fr::from(1u64), -Fr::from(1u64)];
    v.push(-p);
    for _ in 0..4 {
        let bits = rng.gen_range(0..n.min(254).max(1));
        let mut x = Fr::rand(rng).into_bigint();
        for i in bits as usize..256 {
            x.as_mut()[i / 64] &= !(1u64 << (i % 64));
        }
        v.push(Fr::from_bigint(x).unwrap_or(Fr::zero()));
        v.push(Fr::rand(rng));
    }
    v.iter().map(fe).collect()
}

pub fn assert_zero_suite(rng: &mut StdRng, cases: usize) -> Tally {
    let mut t = Tally::default();
    let nw = 5u32;
    for case in 0..cases {
        let n_mul = rng.gen_range(0..4);
        let n_lin = rng.gen_range(0..4);
        let mut e = Expression::<FieldElement>::default();
        for _ in 0..n_mul {
            let k = if rng.gen_bool(0.1) { FieldElement::one() } else { rand_fe(rng) };
            e.mul_terms.push((k, Witness(rng.gen_range(0..nw)), Witness(rng.gen_range(0..nw))));
        }
        for _ in 0..n_lin {
            e.linear_combinations.push((rand_fe(rng), Witness(rng.gen_range(0..nw))));
        }
        e.q_c = if rng.gen_bool(0.5) { FieldElement::zero() } else { rand_fe(rng) };
        let mut vals: Vec<FieldElement> = (0..nw).map(|_| rand_fe(rng)).collect();
        // Make about half the cases satisfying by solving for a witness that appears only linearly.
        if case % 2 == 0 {
            let in_mul: BTreeSet<u32> = e.mul_terms.iter().flat_map(|(_, a, b)| [a.0, b.0]).collect();
            if let Some((_, w)) = e.linear_combinations.iter().find(|(_, w)| !in_mul.contains(&w.0)) {
                let w = *w;
                let coef: FieldElement =
                    e.linear_combinations.iter().filter(|(_, x)| *x == w).fold(FieldElement::zero(), |a, (k, _)| a + *k);
                if !coef.is_zero() {
                    vals[w.0 as usize] = FieldElement::zero();
                    let rest_v = eval_expr(&e, &vals);
                    vals[w.0 as usize] = -(rest_v / coef);
                }
            }
        }
        let c = circuit(vec![Opcode::AssertZero(e)]);
        t.record("assert_zero", &c, &wmap(&vals), true);
    }
    t
}

pub fn range_suite(rng: &mut StdRng) -> Tally {
    let mut t = Tally::default();
    for n in [0u32, 1, 2, 3, 4, 5, 8] {
        let c = circuit(vec![Opcode::BlackBoxFuncCall(BlackBoxFuncCall::RANGE {
            input: FunctionInput::Witness(Witness(0)),
            num_bits: n,
        })]);
        for x in 0..(1u128 << (n + 1)) + 3 {
            t.record("range-small", &c, &wmap(&[FieldElement::from(x)]), n <= 16);
        }
        for x in edge_values(n, rng) {
            t.record("range-small", &c, &wmap(&[x]), n <= 16);
        }
    }
    for n in [16u32, 31, 32, 63, 64, 65, 100, 127, 128, 200, 253, 254, 255, 256, 300] {
        let c = circuit(vec![Opcode::BlackBoxFuncCall(BlackBoxFuncCall::RANGE {
            input: FunctionInput::Witness(Witness(0)),
            num_bits: n,
        })]);
        for x in edge_values(n, rng) {
            t.record("range-wide", &c, &wmap(&[x]), false);
        }
        // constant input
        for x in edge_values(n, rng).into_iter().take(6) {
            let cc = circuit(vec![Opcode::BlackBoxFuncCall(BlackBoxFuncCall::RANGE {
                input: FunctionInput::Constant(x),
                num_bits: n,
            })]);
            t.record("range-const", &cc, &wmap(&[]), false);
        }
    }
    t
}

fn logic(is_and: bool, n: u32, lhs: FunctionInput<FieldElement>, rhs: FunctionInput<FieldElement>) -> Circuit<FieldElement> {
    let output = Witness(2);
    let call = if is_and {
        BlackBoxFuncCall::AND { lhs, rhs, num_bits: n, output }
    } else {
        BlackBoxFuncCall::XOR { lhs, rhs, num_bits: n, output }
    };
    circuit(vec![Opcode::BlackBoxFuncCall(call)])
}

fn bitop(is_and: bool, a: &Fr, b: &Fr) -> Fr {
    let (x, y) = (a.into_bigint(), b.into_bigint());
    let mut out = x;
    for i in 0..out.as_ref().len() {
        out.as_mut()[i] = if is_and { x.as_ref()[i] & y.as_ref()[i] } else { x.as_ref()[i] ^ y.as_ref()[i] };
    }
    Fr::from_bigint(out).unwrap_or(Fr::zero())
}

pub fn logic_suite(rng: &mut StdRng) -> Tally {
    let mut t = Tally::default();
    for is_and in [true, false] {
        let fam = if is_and { "and" } else { "xor" };
        for n in 1u32..=3 {
            let c = logic(is_and, n, FunctionInput::Witness(Witness(0)), FunctionInput::Witness(Witness(1)));
            let lim = 1u128 << (n + 1);
            for a in 0..lim {
                for b in 0..lim {
                    let good = bitop(is_and, &Fr::from(a), &Fr::from(b));
                    for o in [fe(&good), fe(&(good + Fr::from(1u64))), FieldElement::from(rng.gen_range(0..lim))] {
                        t.record(&format!("{fam}-small"), &c, &wmap(&[a.into(), b.into(), o]), true);
                    }
                }
            }
        }
        for n in [8u32, 16, 32, 64, 128, 200, 254] {
            let c = logic(is_and, n, FunctionInput::Witness(Witness(0)), FunctionInput::Witness(Witness(1)));
            let ev = edge_values(n, rng);
            for a in &ev {
                for b in ev.iter().take(6) {
                    let good = bitop(is_and, &to_fr(a), &to_fr(b));
                    for o in [fe(&good), fe(&(good + Fr::from(1u64))), rand_fe(rng)] {
                        t.record(&format!("{fam}-wide"), &c, &wmap(&[*a, *b, o]), false);
                    }
                }
            }
            // constant operand
            let k = ev[3];
            let cc = logic(is_and, n, FunctionInput::Witness(Witness(0)), FunctionInput::Constant(k));
            for a in ev.iter().take(8) {
                let good = bitop(is_and, &to_fr(a), &to_fr(&k));
                for o in [fe(&good), rand_fe(rng)] {
                    t.record(&format!("{fam}-const"), &cc, &wmap(&[*a, FieldElement::zero(), o]), false);
                }
            }
        }
    }
    t
}

/// Random programs of 1 to 3 reads and writes on one block of 1 to 4 cells; indices run one past the end.
pub fn memory_suite(rng: &mut StdRng, cases: usize) -> Tally {
    let mut t = Tally::default();
    for case in 0..cases {
        let len = rng.gen_range(1..=4usize);
        let nops = rng.gen_range(1..=3usize);
        // witnesses: cells 0..len, then (index, value) per op
        let mut ops = vec![Opcode::MemoryInit {
            block_id: BlockId::new(0),
            init: (0..len as u32).map(Witness).collect(),
            block_type: BlockType::Memory,
        }];
        let mut vals: Vec<FieldElement> = (0..len).map(|_| FieldElement::from(rng.gen_range(0..5u128))).collect();
        let mut state = vals.clone();
        for k in 0..nops {
            let iw = Witness((len + 2 * k) as u32);
            let vw = Witness((len + 2 * k + 1) as u32);
            let write = rng.gen_bool(0.4);
            let idx = if rng.gen_bool(0.85) { rng.gen_range(0..len) } else { len };
            let value = if write {
                FieldElement::from(rng.gen_range(0..5u128))
            } else if idx < len && (case % 3 != 0 || rng.gen_bool(0.5)) {
                state[idx]
            } else {
                FieldElement::from(rng.gen_range(0..5u128))
            };
            if write && idx < len {
                state[idx] = value;
            }
            vals.push(FieldElement::from(idx as u128));
            vals.push(value);
            let operation = if write { MemOpKind::Write } else { MemOpKind::Read };
            ops.push(Opcode::MemoryOp { block_id: BlockId::new(0), op: MemOp { operation, index: iw, value: vw } });
        }
        let c = circuit(ops);
        t.record("memory", &c, &wmap(&vals), true);
    }
    t
}

/// Every opcode outside the supported set must fail closed with `Unsupported`.
pub fn unsupported_suite() -> Vec<(String, Result<(), String>)> {
    let w = |i: u32| FunctionInput::Witness(Witness(i));
    let ws = |n: usize| (0..n as u32).map(w).collect::<Vec<_>>();
    let outs = |n: u32| (100..100 + n).map(Witness).collect::<Vec<_>>();
    let arr16: Box<[FunctionInput<FieldElement>; 16]> = Box::new(std::array::from_fn(|i| w(i as u32)));
    let arr32: Box<[FunctionInput<FieldElement>; 32]> = Box::new(std::array::from_fn(|i| w(i as u32)));
    let arr64: Box<[FunctionInput<FieldElement>; 64]> = Box::new(std::array::from_fn(|i| w(i as u32)));
    let wout32: Box<[Witness; 32]> = Box::new(std::array::from_fn(|i| Witness(100 + i as u32)));
    let cases: Vec<(&str, Opcode<FieldElement>)> = vec![
        ("AES128Encrypt", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::AES128Encrypt { inputs: ws(16), iv: arr16.clone(), key: arr16.clone(), outputs: outs(16) })),
        ("Blake2s", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::Blake2s { inputs: ws(4), outputs: wout32.clone() })),
        ("Blake3", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::Blake3 { inputs: ws(4), outputs: wout32.clone() })),
        ("EcdsaSecp256k1", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::EcdsaSecp256k1 { public_key_x: arr32.clone(), public_key_y: arr32.clone(), signature: arr64.clone(), hashed_message: arr32.clone(), predicate: w(0), output: Witness(200) })),
        ("EcdsaSecp256r1", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::EcdsaSecp256r1 { public_key_x: arr32.clone(), public_key_y: arr32.clone(), signature: arr64.clone(), hashed_message: arr32.clone(), predicate: w(0), output: Witness(200) })),
        ("MultiScalarMul", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::MultiScalarMul { points: ws(3), scalars: ws(2), predicate: w(0), outputs: (Witness(100), Witness(101)) })),
        ("EmbeddedCurveAdd", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::EmbeddedCurveAdd { input1: Box::new([w(0), w(1)]), input2: Box::new([w(2), w(3)]), predicate: w(4), outputs: (Witness(100), Witness(101)) })),
        ("Keccakf1600", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::Keccakf1600 { inputs: Box::new(std::array::from_fn(|i| w(i as u32))), outputs: Box::new(std::array::from_fn(|i| Witness(100 + i as u32))) })),
        ("RecursiveAggregation", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::RecursiveAggregation { verification_key: ws(2), proof: ws(2), public_inputs: ws(1), key_hash: w(0), proof_type: 0, predicate: w(1) })),
        ("Poseidon2Permutation", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::Poseidon2Permutation { inputs: ws(4), outputs: outs(4) })),
        ("Sha256Compression", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::Sha256Compression { inputs: arr16.clone(), hash_values: Box::new(std::array::from_fn(|i| w(i as u32))), outputs: Box::new(std::array::from_fn(|i| Witness(100 + i as u32))) })),
        ("Call", Opcode::Call { id: AcirFunctionId::new(1), inputs: vec![Witness(0)], outputs: vec![Witness(100)], predicate: Expression::one() }),
        ("MemoryInit(CallData)", Opcode::MemoryInit { block_id: BlockId::new(0), init: vec![Witness(0)], block_type: BlockType::CallData(0) }),
        ("MemoryInit(ReturnData)", Opcode::MemoryInit { block_id: BlockId::new(0), init: vec![Witness(0)], block_type: BlockType::ReturnData }),
        ("AND 255 bits", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::AND { lhs: w(0), rhs: w(1), num_bits: 255, output: Witness(2) })),
        ("XOR 0 bits", Opcode::BlackBoxFuncCall(BlackBoxFuncCall::XOR { lhs: w(0), rhs: w(1), num_bits: 0, output: Witness(2) })),
    ];
    let mut out = Vec::new();
    for (name, op) in cases {
        // Satisfying placeholder values for every witness the opcode could name: zeros.
        let mut m = WitnessMap::new();
        for i in 0..300u32 {
            m.insert(Witness(i), FieldElement::zero());
        }
        let res = match lower(&circuit(vec![op]), &m) {
            Err(LowerError::Unsupported { .. }) => Ok(()),
            Err(e) => Err(format!("failed, but not as Unsupported: {e}")),
            Ok(_) => Err("lowered without error (fails open)".into()),
        };
        out.push((name.to_string(), res));
    }
    // A Brillig call carries no constraint in ACVM's validator; it must add no row.
    let brillig = circuit(vec![Opcode::BrilligCall {
        id: BrilligFunctionId::new(0),
        inputs: vec![],
        outputs: vec![],
        predicate: Expression::one(),
    }]);
    let res = match lower(&brillig, &WitnessMap::new()) {
        Ok(l) if l.r1cs.rows.is_empty() => Ok(()),
        Ok(l) => Err(format!("BrilligCall added {} rows", l.r1cs.rows.len())),
        Err(e) => Err(format!("BrilligCall failed: {e}")),
    };
    out.push(("BrilligCall (no constraint)".into(), res));
    out
}

pub struct SuiteReport {
    pub families: BTreeMap<String, Tally>,
    pub unsupported: Vec<(String, Result<(), String>)>,
}

pub fn run_all(seed: u64, scale: usize) -> SuiteReport {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut families = BTreeMap::new();
    families.insert("assert_zero".to_string(), assert_zero_suite(&mut rng, 400 * scale));
    families.insert("range".to_string(), range_suite(&mut rng));
    families.insert("and_xor".to_string(), logic_suite(&mut rng));
    families.insert("memory".to_string(), memory_suite(&mut rng, 300 * scale));
    SuiteReport { families, unsupported: unsupported_suite() }
}

/// Whole-program check on a Noir package: compile, execute, lower, then mutate single ACIR witnesses and compare
/// ACVM's verdict with the R1CS's, and check that linear elimination keeps satisfiability. Returns a JSON summary
/// with a `status` of `pass`, `fail` (a disagreement: a bug), or the stage that stopped the program
/// (`compile-error`, `multi-function`, `no-inputs`, `execute-error`, `unsupported`).
pub fn program_check(pkg: &std::path::Path, mutations: usize, seed: u64) -> serde_json::Value {
    use crate::{noir, r1cs};
    use serde_json::json;
    let name = pkg.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let program = match noir::compile(pkg) {
        Ok(p) => p,
        Err(_) => return json!({"package": name, "status": "compile-error"}),
    };
    let circuit = match noir::main_circuit(&program) {
        Ok(c) => c.clone(),
        Err(e) => return json!({"package": name, "status": "multi-function", "detail": e}),
    };
    let structural = || circuit.opcodes.iter().find_map(crate::lower::unsupported_reason);
    let prover = match std::fs::read_to_string(pkg.join("Prover.toml")) {
        Ok(p) => p,
        Err(_) if program.abi.parameters.is_empty() => String::new(),
        Err(_) => return json!({"package": name, "status": "no-inputs", "unsupported": structural()}),
    };
    let witness = match noir::execute(&program, &prover) {
        Ok(w) => w,
        Err(e) => {
            return match structural() {
                Some(what) => json!({"package": name, "status": "unsupported", "detail": what}),
                None => json!({"package": name, "status": "execute-error", "detail": e}),
            };
        }
    };
    if !acvm_accepts(&circuit, &witness) {
        return json!({"package": name, "status": "fail", "detail": "ACVM validator rejects the executed witness"});
    }
    let low = match lower(&circuit, &witness) {
        Ok(l) => l,
        Err(LowerError::Unsupported { what, .. }) => {
            return json!({"package": name, "status": "unsupported", "detail": what});
        }
        Err(e) => return json!({"package": name, "status": "fail", "detail": e.to_string()}),
    };
    if !low.r1cs.is_satisfied() {
        return json!({"package": name, "status": "fail", "detail": "honest witness does not satisfy the R1CS"});
    }
    let mut reduced = low.r1cs.clone();
    let elim = r1cs::eliminate_linear(&mut reduced, crate::ELIM_MAX_OCCURRENCES);
    if let Err(e) = r1cs::check_publics_kept(&elim, reduced.num_public) {
        return json!({"package": name, "status": "fail", "detail": e});
    }
    let mut rng = StdRng::seed_from_u64(seed);
    let witnesses: Vec<Witness> = witness.clone().into_iter().map(|(w, _)| w).collect();
    let mutations = if witnesses.is_empty() { 0 } else { mutations };
    let (mut agree, mut acvm_rejects, mut elim_agree) = (0usize, 0usize, 0usize);
    let mut problems: Vec<String> = Vec::new();
    for _ in 0..mutations {
        let mut w2 = witness.clone();
        let target = witnesses[rng.gen_range(0..witnesses.len())];
        let old = w2[&target];
        let new = match rng.gen_range(0..3) {
            0 => old + FieldElement::one(),
            1 => old - FieldElement::one(),
            _ => rand_fe(&mut rng),
        };
        w2.insert(target, new);
        let acvm = acvm_accepts(&circuit, &w2);
        acvm_rejects += !acvm as usize;
        let l2 = match lower(&circuit, &w2) {
            Ok(l) => l,
            Err(e) => {
                problems.push(format!("lowering failed on a mutated witness: {e}"));
                continue;
            }
        };
        let pre = l2.r1cs.is_satisfied();
        if pre == acvm {
            agree += 1;
        } else {
            problems.push(format!("w{} mutated: acvm {acvm} r1cs {pre}", target.0));
        }
        let vals = l2.r1cs.values.clone();
        let post = reduced.rows.iter().all(|row| row.holds(&vals));
        let mut restored = vals.clone();
        r1cs::restore_eliminated(&mut restored, &elim);
        let pre_restored = l2.r1cs.rows.iter().all(|row| row.holds(&restored));
        if (!pre || post) && post == pre_restored {
            elim_agree += 1;
        } else {
            problems.push(format!("w{} mutated: elimination pre {pre} post {post} restored {pre_restored}", target.0));
        }
    }
    json!({
        "package": name,
        "status": if problems.is_empty() { "pass" } else { "fail" },
        "acir_opcodes": circuit.opcodes.len(),
        "r1cs_rows": low.r1cs.rows.len(),
        "rows_after_elimination": reduced.rows.len(),
        "mutations": mutations,
        "acvm_rejects": acvm_rejects,
        "verdicts_agree": agree,
        "elimination_agrees": elim_agree,
        "problems": problems.iter().take(5).collect::<Vec<_>>(),
    })
}
