//! Rank-1 constraint systems over the BLS12-381 scalar field.
//!
//! Variables are indexed `0..values.len()`. The constant one is not a variable: every linear combination carries its
//! own constant term. Variables `0..num_public` are the public inputs, in order.

use ark_bls12_381::Fr;
use ark_ff::{Field, PrimeField, Zero};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lin {
    pub terms: Vec<(Fr, usize)>,
    pub constant: Fr,
}

impl Lin {
    pub fn constant(c: Fr) -> Self {
        Lin { terms: vec![], constant: c }
    }
    pub fn one() -> Self {
        Self::constant(Fr::from(1u64))
    }
    pub fn zero() -> Self {
        Self::constant(Fr::zero())
    }
    pub fn var(id: usize) -> Self {
        Lin { terms: vec![(Fr::from(1u64), id)], constant: Fr::zero() }
    }
    pub fn scaled(&self, k: Fr) -> Self {
        Lin { terms: self.terms.iter().map(|(c, id)| (*c * k, *id)).collect(), constant: self.constant * k }
    }
    pub fn plus(&self, other: &Lin) -> Self {
        let mut terms = self.terms.clone();
        terms.extend_from_slice(&other.terms);
        Lin { terms, constant: self.constant + other.constant }
    }
    pub fn minus(&self, other: &Lin) -> Self {
        self.plus(&other.scaled(-Fr::from(1u64)))
    }
    /// Merge repeated variables and drop zero coefficients.
    pub fn normalized(&self) -> Self {
        let mut m: BTreeMap<usize, Fr> = BTreeMap::new();
        for (k, id) in &self.terms {
            *m.entry(*id).or_insert(Fr::zero()) += *k;
        }
        Lin { terms: m.into_iter().filter(|(_, k)| !k.is_zero()).map(|(id, k)| (k, id)).collect(), constant: self.constant }
    }
    pub fn is_constant(&self) -> bool {
        self.terms.iter().all(|(k, _)| k.is_zero())
    }
    pub fn eval(&self, values: &[Fr]) -> Fr {
        self.terms.iter().fold(self.constant, |acc, (k, id)| acc + *k * values[*id])
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub a: Lin,
    pub b: Lin,
    pub c: Lin,
}

impl Row {
    pub fn holds(&self, values: &[Fr]) -> bool {
        self.a.eval(values) * self.b.eval(values) == self.c.eval(values)
    }
}

/// A variable removed by linear elimination, with the definition it was replaced by:
/// `var = sum(terms) + constant`. The terms name only variables still present after every later elimination,
/// or variables eliminated later (so definitions are applied in reverse order to rebuild a full assignment).
#[derive(Clone, Debug)]
pub struct Eliminated {
    pub var: usize,
    pub def: Lin,
}

#[derive(Clone, Debug, Default)]
pub struct R1cs {
    pub rows: Vec<Row>,
    /// One assignment for every variable (the honest witness, or a test assignment).
    pub values: Vec<Fr>,
    pub num_public: usize,
}

impl R1cs {
    pub fn new_var(&mut self, v: Fr) -> usize {
        self.values.push(v);
        self.values.len() - 1
    }
    pub fn push(&mut self, a: Lin, b: Lin, c: Lin) {
        self.rows.push(Row { a, b, c });
    }
    /// Index of the first row the current assignment violates.
    pub fn first_unsatisfied(&self) -> Option<usize> {
        self.rows.iter().position(|r| !r.holds(&self.values))
    }
    pub fn is_satisfied(&self) -> bool {
        self.first_unsatisfied().is_none()
    }
    pub fn public_values(&self) -> Vec<Fr> {
        self.values[..self.num_public].to_vec()
    }
    /// Variables that appear in at least one row.
    pub fn used_vars(&self) -> BTreeSet<usize> {
        let mut s = BTreeSet::new();
        for r in &self.rows {
            for l in [&r.a, &r.b, &r.c] {
                for (k, id) in &l.terms {
                    if !k.is_zero() {
                        s.insert(*id);
                    }
                }
            }
        }
        s
    }
}

/// Remove rows of the form `linear == 0` by solving them for one private variable and substituting that variable
/// everywhere else. The eliminated variable then appears in no row, so the reduced system is satisfiable exactly
/// when the original is (the removed row fixes the eliminated variable and nothing else). Public variables are never
/// eliminated. Returns the eliminated variables in elimination order.
pub fn eliminate_linear(r: &mut R1cs, max_occurrences: usize) -> Vec<Eliminated> {
    let num_public = r.num_public;
    let mut occ: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (i, row) in r.rows.iter().enumerate() {
        for l in [&row.a, &row.b, &row.c] {
            for (_, id) in &l.terms {
                occ.entry(*id).or_default().insert(i);
            }
        }
    }
    let mut removed = vec![false; r.rows.len()];
    let mut out = Vec::new();
    for i in 0..r.rows.len() {
        let row = r.rows[i].clone();
        // A * B - C is linear when A or B is a constant.
        let lin = if row.b.is_constant() {
            row.a.scaled(row.b.constant).minus(&row.c)
        } else if row.a.is_constant() {
            row.b.scaled(row.a.constant).minus(&row.c)
        } else {
            continue;
        }
        .normalized();
        let pick = lin
            .terms
            .iter()
            .filter(|(_, id)| *id >= num_public)
            .min_by_key(|(_, id)| occ.get(id).map(|s| s.len()).unwrap_or(0))
            .copied();
        let Some((cv, v)) = pick else { continue };
        if occ.get(&v).map(|s| s.len()).unwrap_or(0) > max_occurrences {
            continue;
        }
        // cv * v + rest == 0  =>  v = -(rest) / cv
        let inv = -cv.inverse().expect("normalized coefficient is nonzero");
        let rest = Lin { terms: lin.terms.iter().filter(|(_, id)| *id != v).copied().collect(), constant: lin.constant };
        let def = rest.scaled(inv);
        removed[i] = true;
        let users: Vec<usize> = occ.get(&v).map(|s| s.iter().copied().collect()).unwrap_or_default();
        for j in users {
            if j == i || removed[j] {
                continue;
            }
            let rj = &mut r.rows[j];
            for l in [&mut rj.a, &mut rj.b, &mut rj.c] {
                let mut k_v = Fr::zero();
                l.terms.retain(|(k, id)| {
                    if *id == v {
                        k_v += *k;
                        false
                    } else {
                        true
                    }
                });
                if !k_v.is_zero() {
                    *l = l.plus(&def.scaled(k_v)).normalized();
                }
            }
            for (_, id) in &def.terms {
                occ.entry(*id).or_default().insert(j);
            }
        }
        occ.remove(&v);
        for (_, id) in &lin.terms {
            if let Some(s) = occ.get_mut(id) {
                s.remove(&i);
            }
        }
        out.push(Eliminated { var: v, def });
    }
    let rows = std::mem::take(&mut r.rows);
    r.rows = rows.into_iter().zip(removed).filter(|(_, d)| !d).map(|(x, _)| x).collect();
    out
}

/// Fail closed if elimination removed a public variable: its value would then be fixed by a definition the
/// verifier never sees, and a proof would accept any value for that public input.
pub fn check_publics_kept(elim: &[Eliminated], num_public: usize) -> Result<(), String> {
    match elim.iter().find(|e| e.var < num_public) {
        Some(e) => Err(format!("linear elimination removed public variable {} of {num_public}", e.var)),
        None => Ok(()),
    }
}

/// Rebuild the eliminated variables from the others, applying definitions in reverse elimination order.
pub fn restore_eliminated(values: &mut [Fr], elim: &[Eliminated]) {
    for e in elim.iter().rev() {
        values[e.var] = e.def.eval(values);
    }
}

pub fn fr_to_hex(x: &Fr) -> String {
    use ark_ff::BigInteger;
    let b = x.into_bigint().to_bytes_be();
    format!("{}{}", "00".repeat(32 - b.len()), hex::encode(b))
}

pub fn fr_from_hex(s: &str) -> Result<Fr, String> {
    let s = s.strip_prefix("0x").unwrap_or(s);
    let bytes = hex::decode(s).map_err(|e| format!("bad hex field element {s}: {e}"))?;
    if bytes.len() != 32 {
        return Err(format!("field element must be 32 bytes, got {}", bytes.len()));
    }
    let x = Fr::from_be_bytes_mod_order(&bytes);
    if fr_to_hex(&x) != s.to_lowercase() {
        return Err(format!("field element {s} is not below the BLS12-381 scalar modulus"));
    }
    Ok(x)
}

/// Drop private variables that appear in no row and renumber the rest (publics keep their positions).
/// Returns old -> new for every kept variable.
pub fn compact(r: &mut R1cs) -> BTreeMap<usize, usize> {
    let used = r.used_vars();
    let mut map = BTreeMap::new();
    let mut values = Vec::new();
    for (id, v) in r.values.iter().enumerate() {
        if id < r.num_public || used.contains(&id) {
            map.insert(id, values.len());
            values.push(*v);
        }
    }
    for row in &mut r.rows {
        for l in [&mut row.a, &mut row.b, &mut row.c] {
            l.terms = l.terms.iter().filter(|(k, _)| !k.is_zero()).map(|(k, id)| (*k, map[id])).collect();
        }
    }
    r.values = values;
    map
}
