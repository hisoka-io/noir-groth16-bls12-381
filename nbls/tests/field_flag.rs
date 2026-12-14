//! What Noir's `bls12_381` cargo feature means inside this build. Upstream, the feature on `noirc_driver` only
//! renames the field that `#[field(...)]` matches by curve name, while ACVM keeps computing over BN254 unless
//! `acvm/bls12_381` is also on (scripts/flag-probe.sh records that on unpatched Noir). Here both are on, so the
//! curve name the frontend matches and the field the program computes in must agree.

use acvm::AcirField;
use ark_ff::{BigInteger, PrimeField};
use std::path::PathBuf;

fn circuit(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("circuits").join(name)
}

#[test]
fn acvm_field_is_the_bls12_381_scalar_field() {
    let acvm_modulus = acvm::FieldElement::modulus().to_bytes_be();
    let bls_modulus = ark_bls12_381::Fr::MODULUS.to_bytes_be();
    let trimmed: Vec<u8> = bls_modulus.iter().copied().skip_while(|b| *b == 0).collect();
    assert_eq!(acvm_modulus, trimmed, "ACVM's FieldElement is not BLS12-381 Fr");
    assert_eq!(acvm::FieldElement::max_num_bits(), 255);
}

#[test]
fn field_attribute_by_name_matches_the_computing_field() {
    let program = nbls::noir::compile(&circuit("flag_probe")).expect("flag_probe compiles");
    let out = nbls::noir::execute_json(&program, "").expect("flag_probe executes");
    let json: serde_json::Value = serde_json::from_str(&out).expect("execution output is JSON");
    let ret = json.get("return").expect("flag_probe returns a value");
    let as_u64 = |v: &serde_json::Value| -> u64 {
        if let Some(n) = v.as_u64() {
            return n;
        }
        let s = v.as_str().unwrap_or_else(|| panic!("unexpected return element {v}"));
        let n = s.strip_prefix("0x").map_or_else(|| s.parse().ok(), |h| u64::from_str_radix(h, 16).ok());
        n.unwrap_or_else(|| panic!("return element {s} is not a u64"))
    };
    let by_name = as_u64(&ret[0]);
    let modulus_bits = as_u64(&ret[1]);
    assert_eq!(modulus_bits, 255, "the program does not compute over a 255-bit field");
    assert_eq!(by_name, 255, "#[field(bls12_381)] was not the variant kept");
}

#[test]
fn field_attribute_by_prime_order_is_rejected_for_the_native_field() {
    // The attribute value is parsed as an integer literal of the native field, and a field's prime order exceeds
    // its largest element, so the documented explicit form cannot name the native field.
    let err = nbls::noir::compile(&circuit("flag_probe_modulus")).expect_err("flag_probe_modulus must not compile");
    let largest_element = (-ark_bls12_381::Fr::from(1u64)).to_string();
    let reasons = err
        .split_once("(errors above): ")
        .map(|(_, reasons)| reasons)
        .unwrap_or_else(|| panic!("compile error carries no diagnostics: {err}"));
    // Two diagnostics and no others: BLS12-381's order is an oversized literal, and the function that carried it is
    // gone. BN254's order is a valid but non-matching field element, so that variant is dropped without an error.
    assert_eq!(
        reasons,
        format!(
            "cannot find `by_modulus` in this scope (not found in this scope); \
             Integer literal is too large (value exceeds limit of {largest_element})"
        )
    );
}
