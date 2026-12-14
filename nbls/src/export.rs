//! The `nbls-r1cs-v1` and `nbls-witness-v1` JSON formats (documented in docs/FORMATS.md).
//!
//! Variable 0 is the constant one. Variables 1..=num_public are the public inputs in statement order. The rest are
//! private. A constraint is [A, B, C]; each side is a list of [variable, coefficient] pairs, coefficients as 32-byte
//! big-endian hex below the scalar modulus. The constraint holds when <A,z> * <B,z> == <C,z>.

use crate::r1cs::{Lin, R1cs, Row, fr_from_hex, fr_to_hex};
use ark_bls12_381::Fr;
use ark_ff::Zero;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const MODULUS_HEX: &str = "73eda753299d7d483339d80809a1d80553bda402fffe5bfeffffffff00000001";

fn side(l: &Lin) -> Value {
    let mut v: Vec<Value> = Vec::new();
    if !l.constant.is_zero() {
        v.push(json!([0, fr_to_hex(&l.constant)]));
    }
    for (k, id) in &l.normalized().terms {
        v.push(json!([id + 1, fr_to_hex(k)]));
    }
    Value::Array(v)
}

pub fn r1cs_json(r: &R1cs, source: &str, acir_witness_of_var: &BTreeMap<usize, u32>) -> Value {
    json!({
        "format": "nbls-r1cs-v1",
        "field": "BLS12-381 scalar field",
        "modulus": MODULUS_HEX,
        "source": source,
        "num_variables": r.values.len() + 1,
        "num_public": r.num_public,
        "num_constraints": r.rows.len(),
        "acir_witness_of_variable": acir_witness_of_var.iter().map(|(v, w)| (format!("{}", v + 1), json!(w))).collect::<serde_json::Map<_, _>>(),
        "constraints": r.rows.iter().map(|row| json!([side(&row.a), side(&row.b), side(&row.c)])).collect::<Vec<_>>(),
    })
}

pub fn witness_json(r: &R1cs) -> Value {
    let mut vals = vec![fr_to_hex(&Fr::from(1u64))];
    vals.extend(r.values.iter().map(fr_to_hex));
    json!({ "format": "nbls-witness-v1", "values": vals })
}

fn parse_side(v: &Value) -> Result<Lin, String> {
    let mut l = Lin::zero();
    for t in v.as_array().ok_or("constraint side is not a list")? {
        let var = t[0].as_u64().ok_or("term variable is not an integer")? as usize;
        let k = fr_from_hex(t[1].as_str().ok_or("term coefficient is not a string")?)?;
        if var == 0 {
            l.constant += k;
        } else {
            l.terms.push((k, var - 1));
        }
    }
    Ok(l)
}

/// Parse an `nbls-r1cs-v1` document; values come from an optional `nbls-witness-v1` document (zeros otherwise).
pub fn r1cs_from_json(j: &Value, witness: Option<&Value>) -> Result<R1cs, String> {
    if j["format"] != "nbls-r1cs-v1" || j["modulus"] != MODULUS_HEX {
        return Err("not an nbls-r1cs-v1 document over the BLS12-381 scalar field".into());
    }
    let n = j["num_variables"].as_u64().ok_or("num_variables missing")? as usize;
    if n == 0 {
        return Err("num_variables must count the constant one".into());
    }
    let num_public = j["num_public"].as_u64().ok_or("num_public missing")? as usize;
    let mut rows = Vec::new();
    for c in j["constraints"].as_array().ok_or("constraints missing")? {
        let row = Row { a: parse_side(&c[0])?, b: parse_side(&c[1])?, c: parse_side(&c[2])? };
        for l in [&row.a, &row.b, &row.c] {
            if l.terms.iter().any(|(_, id)| *id >= n - 1) {
                return Err("constraint names a variable beyond num_variables".into());
            }
        }
        rows.push(row);
    }
    let values = match witness {
        None => vec![Fr::zero(); n - 1],
        Some(w) => {
            let vals = w["values"].as_array().ok_or("witness values missing")?;
            if vals.len() != n {
                return Err(format!("witness has {} values, R1CS has {n} variables", vals.len()));
            }
            if fr_from_hex(vals[0].as_str().ok_or("bad witness value")?)? != Fr::from(1u64) {
                return Err("witness value 0 must be the constant one".into());
            }
            vals[1..]
                .iter()
                .map(|v| fr_from_hex(v.as_str().ok_or("bad witness value")?))
                .collect::<Result<_, _>>()?
        }
    };
    Ok(R1cs { rows, values, num_public })
}
