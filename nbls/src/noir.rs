//! Compile a Noir package over the BLS12-381 scalar field and execute it with ACVM.

use acvm::FieldElement;
use acvm::acir::circuit::Circuit;
use acvm::acir::native_types::WitnessMap;
use acvm::blackbox_solver::StubbedBlackBoxSolver;
use nargo::foreign_calls::DefaultForeignCallBuilder;
use nargo::ops::{compile_program, report_errors};
use nargo::{insert_all_files_for_workspace_into_file_manager, parse_all};
use nargo_toml::{PackageSelection, resolve_workspace_from_toml};
use noirc_abi::input_parser::Format;
use noirc_artifacts::program::CompiledProgram;
use noirc_driver::CompileOptions;
use std::path::Path;
use std::sync::Arc;

pub fn compile(dir: &Path) -> Result<CompiledProgram, String> {
    let dir = dir.canonicalize().map_err(|e| format!("cannot open package {}: {e}", dir.display()))?;
    let toml = dir.join("Nargo.toml");
    let ws = resolve_workspace_from_toml(&toml, PackageSelection::DefaultOrAll, None)
        .map_err(|e| format!("cannot resolve workspace {}: {e}", toml.display()))?;
    let mut fm = ws.new_file_manager();
    insert_all_files_for_workspace_into_file_manager(&ws, &mut fm);
    let parsed = Arc::new(parse_all(&fm));
    let fm = Arc::new(fm);
    let package = ws.into_iter().find(|p| p.is_binary()).ok_or("workspace has no binary package")?;
    let opts = CompileOptions::default();
    match compile_program(&fm, &parsed, &ws, package, &opts, None) {
        Ok((p, _warnings)) => Ok(p),
        Err(e) => {
            let reasons: Vec<String> = e
                .iter()
                .filter(|d| d.is_error())
                .map(|d| {
                    let labels: Vec<&str> =
                        d.secondaries.iter().map(|s| s.message.as_str()).filter(|m| !m.is_empty()).collect();
                    if labels.is_empty() { d.message.clone() } else { format!("{} ({})", d.message, labels.join(", ")) }
                })
                .collect();
            let _ = report_errors::<()>(Err(e), &fm, &parsed, false, true);
            Err(format!("compilation of {} failed (errors above): {}", dir.display(), reasons.join("; ")))
        }
    }
}

/// The single ACIR function of a program; programs with more than one function fail closed.
pub fn main_circuit(program: &CompiledProgram) -> Result<&Circuit<FieldElement>, String> {
    if program.program.functions.len() != 1 {
        return Err(format!(
            "program has {} ACIR functions; only single-function programs are lowered (fails closed)",
            program.program.functions.len()
        ));
    }
    Ok(&program.program.functions[0])
}

/// Execute with the inputs in `prover_toml` (Prover.toml format). Returns the main function's witness.
pub fn execute(program: &CompiledProgram, prover_toml: &str) -> Result<WitnessMap<FieldElement>, String> {
    let mut inputs =
        Format::Toml.parse(prover_toml, &program.abi).map_err(|e| format!("cannot parse inputs: {e}"))?;
    // An expected return value in Prover.toml is bound into the initial witness, so execution checks it.
    let expected_return = inputs.remove(noirc_abi::MAIN_RETURN_NAME);
    let initial =
        program.abi.encode(&inputs, expected_return).map_err(|e| format!("cannot encode inputs: {e}"))?;
    let mut fc = DefaultForeignCallBuilder { output: std::io::sink(), enable_mocks: false }.build();
    let mut stack = nargo::ops::execute_program(&program.program, initial, &StubbedBlackBoxSolver, &mut fc)
        .map_err(|e| format!("execution failed: {e}"))?;
    let top = stack.pop().ok_or("execution produced no witness")?;
    Ok(top.witness)
}

/// ACVM's own witness checker: Ok when every constraint of `circuit` holds on `witness`.
pub fn acvm_accepts(circuit: &Circuit<FieldElement>, witness: &WitnessMap<FieldElement>) -> Result<(), String> {
    acvm::compiler::validator::validate_witness(&StubbedBlackBoxSolver, witness, circuit).map_err(|e| format!("{e}"))
}

/// Execute and return the program's inputs and return value as Noir's JSON input format (`return` holds the
/// return value), for witness builders.
pub fn execute_json(program: &CompiledProgram, prover_toml: &str) -> Result<String, String> {
    let witness = execute(program, prover_toml)?;
    let (mut map, ret) = program.abi.decode(&witness).map_err(|e| format!("cannot decode the witness: {e}"))?;
    if let Some(ret) = ret {
        map.insert(noirc_abi::MAIN_RETURN_NAME.to_owned(), ret);
    }
    Format::Json.serialize(&map, &program.abi).map_err(|e| format!("cannot serialize: {e}"))
}
