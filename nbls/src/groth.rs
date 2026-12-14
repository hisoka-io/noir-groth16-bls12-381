//! Groth16 on BLS12-381 over an `R1cs` (arkworks), and the EIP-2537 byte encodings used by the Solidity verifier.

use crate::r1cs::{Lin, R1cs, fr_from_hex, fr_to_hex};
use ark_bls12_381::{Bls12_381, Fq, Fq2, Fr, G1Affine, G2Affine};
use ark_ec::AffineRepr;
use ark_ff::{BigInteger, PrimeField, Zero};
use ark_groth16::{Groth16, Proof, ProvingKey, VerifyingKey};
use ark_relations::gr1cs::{
    ConstraintSynthesizer, ConstraintSystemRef, LinearCombination, SynthesisError, Variable,
};
use ark_snark::SNARK;
use rand::rngs::OsRng;

/// Synthesizes an `R1cs` for arkworks: variables `0..num_public` become instance variables in order, the rest
/// witnesses; each row becomes one R1CS constraint.
pub struct Circ<'a>(pub &'a R1cs);

impl ConstraintSynthesizer<Fr> for Circ<'_> {
    fn generate_constraints(self, cs: ConstraintSystemRef<Fr>) -> Result<(), SynthesisError> {
        let r = self.0;
        let mut vars = Vec::with_capacity(r.values.len());
        for (id, v) in r.values.iter().enumerate() {
            let var = if id < r.num_public {
                cs.new_input_variable(|| Ok(*v))?
            } else {
                cs.new_witness_variable(|| Ok(*v))?
            };
            vars.push(var);
        }
        let lc = |l: &Lin| {
            let mut out = LinearCombination::<Fr>::zero();
            if !l.constant.is_zero() {
                out += (l.constant, Variable::One);
            }
            for (k, id) in &l.terms {
                out += (*k, vars[*id]);
            }
            out
        };
        for row in &r.rows {
            let (a, b, c) = (lc(&row.a), lc(&row.b), lc(&row.c));
            cs.enforce_r1cs_constraint(|| a.clone(), || b.clone(), || c.clone())?;
        }
        Ok(())
    }
}

/// A development setup from the operating system's randomness: one party knows the toxic waste for a moment and
/// discards it. Never a ceremony; keys from it are test keys.
pub fn dev_setup(r: &R1cs) -> Result<ProvingKey<Bls12_381>, String> {
    let (pk, _vk) = Groth16::<Bls12_381>::circuit_specific_setup(Circ(r), &mut OsRng)
        .map_err(|e| format!("setup failed: {e}"))?;
    Ok(pk)
}

pub fn prove(pk: &ProvingKey<Bls12_381>, r: &R1cs) -> Result<Proof<Bls12_381>, String> {
    Groth16::<Bls12_381>::prove(pk, Circ(r), &mut OsRng).map_err(|e| format!("prove failed: {e}"))
}

pub fn verify(vk: &VerifyingKey<Bls12_381>, publics: &[Fr], proof: &Proof<Bls12_381>) -> Result<bool, String> {
    if publics.len() + 1 != vk.gamma_abc_g1.len() {
        return Ok(false);
    }
    Groth16::<Bls12_381>::verify(vk, publics, proof).map_err(|e| format!("verify failed: {e}"))
}

fn fq_hex64(x: &Fq) -> String {
    let b = x.into_bigint().to_bytes_be();
    format!("{}{}", "00".repeat(64 - b.len()), hex::encode(b))
}
/// EIP-2537 G1 encoding: x || y, each Fp in 64 bytes (16 zero bytes then 48 big-endian); infinity is 128 zero bytes.
pub fn g1_hex(p: &G1Affine) -> String {
    if p.is_zero() {
        return "00".repeat(128);
    }
    format!("{}{}", fq_hex64(&p.x), fq_hex64(&p.y))
}
fn fq2_hex(x: &Fq2) -> String {
    format!("{}{}", fq_hex64(&x.c0), fq_hex64(&x.c1))
}
/// EIP-2537 G2 encoding: x.c0 || x.c1 || y.c0 || y.c1, 64 bytes each.
pub fn g2_hex(p: &G2Affine) -> String {
    if p.is_zero() {
        return "00".repeat(256);
    }
    format!("{}{}", fq2_hex(&p.x), fq2_hex(&p.y))
}

/// Verifying key in EIP-2537 encoding, with beta, gamma and delta already negated for the pairing check
/// e(A,B) * e(alpha,-beta) * e(L,-gamma) * e(C,-delta) == 1.
pub fn vk_json(vk: &VerifyingKey<Bls12_381>, provenance: &str) -> serde_json::Value {
    serde_json::json!({
        "format": "nbls-groth16-vk-v1",
        "curve": "BLS12-381",
        "encoding": "EIP-2537 (Fp as 64 bytes, Fp2 as c0||c1)",
        "provenance": provenance,
        "n_public": vk.gamma_abc_g1.len() - 1,
        "alpha_g1": g1_hex(&vk.alpha_g1),
        "neg_beta_g2": g2_hex(&-vk.beta_g2),
        "neg_gamma_g2": g2_hex(&-vk.gamma_g2),
        "neg_delta_g2": g2_hex(&-vk.delta_g2),
        "ic": vk.gamma_abc_g1.iter().map(g1_hex).collect::<Vec<_>>(),
    })
}

/// Proof and public inputs: `proof` is the 512-byte verifier calldata A (G1) || B (G2) || C (G1).
pub fn proof_json(proof: &Proof<Bls12_381>, publics: &[Fr]) -> serde_json::Value {
    serde_json::json!({
        "format": "nbls-groth16-proof-v1",
        "curve": "BLS12-381",
        "proof": format!("{}{}{}", g1_hex(&proof.a), g2_hex(&proof.b), g1_hex(&proof.c)),
        "public_inputs": publics.iter().map(fr_to_hex).collect::<Vec<_>>(),
    })
}

pub fn publics_from_json(j: &serde_json::Value) -> Result<Vec<Fr>, String> {
    j["public_inputs"]
        .as_array()
        .ok_or("public_inputs missing")?
        .iter()
        .map(|v| fr_from_hex(v.as_str().ok_or("public input is not a string")?))
        .collect()
}

pub fn write_bin<T: ark_serialize::CanonicalSerialize>(path: &std::path::Path, x: &T) -> Result<(), String> {
    let mut buf = Vec::new();
    x.serialize_uncompressed(&mut buf).map_err(|e| format!("serialize: {e}"))?;
    std::fs::write(path, buf).map_err(|e| format!("write {}: {e}", path.display()))
}

pub fn read_bin<T: ark_serialize::CanonicalDeserialize>(path: &std::path::Path) -> Result<T, String> {
    let buf = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    T::deserialize_uncompressed(&buf[..]).map_err(|e| format!("deserialize {}: {e}", path.display()))
}
