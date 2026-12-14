//! nbls: Noir programs compiled over the BLS12-381 scalar field, lowered from ACIR to R1CS, proved with Groth16 on
//! BLS12-381 and verified on Ethereum through the EIP-2537 precompiles.

pub mod ceremony;
pub mod difftest;
pub mod export;
pub mod groth;
pub mod lower;
pub mod noir;
pub mod r1cs;
pub mod solidity;

use std::collections::BTreeMap;

/// Default cap on how many rows a variable may appear in for linear elimination to pick it.
pub const ELIM_MAX_OCCURRENCES: usize = 64;

pub struct Built {
    pub r1cs: r1cs::R1cs,
    pub counts: lower::Counts,
    pub acir_opcodes: usize,
    pub rows_lowered: usize,
    pub rows_eliminated: usize,
    /// R1CS variable -> ACIR witness index, for variables that are ACIR witnesses.
    pub acir_witness_of_var: BTreeMap<usize, u32>,
    pub compile_s: f64,
    pub execute_s: f64,
    pub lower_s: f64,
}

/// Compile, execute with Prover.toml, check with ACVM's validator, lower, check every row, eliminate linear rows,
/// compact, and check every row again.
pub fn build(pkg: &std::path::Path, eliminate: bool) -> Result<Built, String> {
    use std::time::Instant;
    let t0 = Instant::now();
    let program = noir::compile(pkg)?;
    let compile_s = t0.elapsed().as_secs_f64();
    let circuit = noir::main_circuit(&program)?;
    let prover = std::fs::read_to_string(pkg.join("Prover.toml"))
        .map_err(|e| format!("cannot read {}: {e}", pkg.join("Prover.toml").display()))?;
    let t1 = Instant::now();
    let witness = noir::execute(&program, &prover)?;
    let execute_s = t1.elapsed().as_secs_f64();
    noir::acvm_accepts(circuit, &witness).map_err(|e| format!("ACVM validator rejects the executed witness: {e}"))?;
    let t2 = Instant::now();
    let low = lower::lower(circuit, &witness).map_err(|e| e.to_string())?;
    let mut r = low.r1cs;
    if let Some(i) = r.first_unsatisfied() {
        return Err(format!("lowered R1CS row {i} is not satisfied by the executed witness"));
    }
    let rows_lowered = r.rows.len();
    let mut rows_eliminated = 0;
    if eliminate {
        let elim = r1cs::eliminate_linear(&mut r, ELIM_MAX_OCCURRENCES);
        r1cs::check_publics_kept(&elim, r.num_public)?;
        rows_eliminated = elim.len();
    }
    let map = r1cs::compact(&mut r);
    if let Some(i) = r.first_unsatisfied() {
        return Err(format!("reduced R1CS row {i} is not satisfied by the executed witness"));
    }
    let lower_s = t2.elapsed().as_secs_f64();
    let acir_witness_of_var =
        low.var_of.iter().filter_map(|(w, v)| map.get(v).map(|nv| (*nv, *w))).collect::<BTreeMap<_, _>>();
    Ok(Built {
        r1cs: r,
        counts: low.counts,
        acir_opcodes: circuit.opcodes.len(),
        rows_lowered,
        rows_eliminated,
        acir_witness_of_var,
        compile_s,
        execute_s,
        lower_s,
    })
}
