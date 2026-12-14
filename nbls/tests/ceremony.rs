//! Phase-2 ceremony on Zcash's phase1radix2m10 (run scripts/fetch-phase1.sh 10 first): three contributions, proofs
//! with the resulting key, and rejection of every broken or tampered chain below.

use ark_bls12_381::{Fr, G1Affine, G1Projective};
use ark_ec::{AffineRepr, CurveGroup};
use ark_ff::UniformRand;
use nbls::ceremony::{self, Params, Phase1};
use nbls::groth;
use nbls::r1cs::{Lin, R1cs};
use rand::rngs::OsRng;
use std::path::PathBuf;

fn phase1() -> Phase1 {
    let dir = std::env::var("NBLS_PHASE1_DIR").map(PathBuf::from).unwrap_or_else(|_| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("phase1")
    });
    Phase1::read(&dir.join("phase1radix2m10")).expect("phase1radix2m10 missing: run scripts/fetch-phase1.sh 10")
}

/// t_0 = x (public), t_{i+1} = t_i^2 + t_i, 700 rows: a domain of 1024.
fn circuit(x: u64) -> R1cs {
    let mut r = R1cs::default();
    let xv = Fr::from(x);
    let x_id = r.new_var(xv);
    r.num_public = 1;
    let mut prev = x_id;
    for _ in 0..700 {
        let v = r.values[prev] * r.values[prev] + r.values[prev];
        let t = r.new_var(v);
        r.push(Lin::var(prev), Lin::var(prev), Lin::var(t).minus(&Lin::var(prev)));
        prev = t;
    }
    r
}

fn clone(p: &Params) -> Params {
    Params { pk: p.pk.clone(), cs_hash: p.cs_hash, contributions: p.contributions.clone() }
}

#[test]
fn three_contributors_then_broken_chains_rejected() {
    let p1 = phase1();
    p1.check().expect("phase-1 file consistent");
    let r = circuit(3);
    assert!(r.is_satisfied());
    let p0 = ceremony::initial(&r, &p1).expect("initial");
    let mut p = clone(&p0);
    let mut steps = vec![clone(&p0)];
    for _ in 0..3 {
        ceremony::contribute(&mut p).expect("contribute");
        steps.push(clone(&p));
    }
    for i in 0..3 {
        ceremony::verify_step(&steps[i], &steps[i + 1]).expect("honest step");
    }
    let hashes = ceremony::verify_chain(&p0, &p).expect("honest chain");
    assert_eq!(hashes.len(), 3);

    // The ceremony key proves and verifies; a wrong public input is rejected.
    let proof = groth::prove(&p.pk, &r).expect("prove");
    assert!(groth::verify(&p.pk.vk, &r.public_values(), &proof).unwrap());
    assert!(!groth::verify(&p.pk.vk, &[Fr::from(4u64)], &proof).unwrap());
    // A proof from the initial (delta = 1, toxic waste known) parameters does not verify under the final key.
    let proof0 = groth::prove(&p0.pk, &r).expect("prove");
    assert!(!groth::verify(&p.pk.vk, &r.public_values(), &proof0).unwrap());

    let mut rejected = Vec::new();
    let mut expect_reject = |name: &str, res: Result<(), String>| {
        assert!(res.is_err(), "{name}: accepted");
        rejected.push(format!("{name}: {}", res.unwrap_err()));
    };
    // 1. Fork: the third contributor builds on the first file instead of the second.
    let mut fork = clone(&steps[1]);
    ceremony::contribute(&mut fork).unwrap();
    expect_reject("fork", ceremony::verify_step(&steps[2], &fork).map(|_| ()));
    // 2. A contribution dropped from the middle of the record.
    let mut dropped = clone(&p);
    dropped.contributions.remove(1);
    expect_reject("dropped", ceremony::verify_chain(&p0, &dropped).map(|_| ()));
    // 3. Contributions reordered.
    let mut swapped = clone(&p);
    swapped.contributions.swap(0, 1);
    expect_reject("reordered", ceremony::verify_chain(&p0, &swapped).map(|_| ()));
    // 4. One L element changed.
    let mut bad_l = clone(&p);
    bad_l.pk.l_query[7] = (bad_l.pk.l_query[7].into_group() + G1Affine::generator()).into_affine();
    expect_reject("tampered L", ceremony::verify_chain(&p0, &bad_l).map(|_| ()));
    expect_reject("tampered L step", ceremony::verify_step(&steps[2], &bad_l).map(|_| ()));
    // 5. One H element changed.
    let mut bad_h = clone(&p);
    bad_h.pk.h_query[3] = (bad_h.pk.h_query[3] * Fr::from(2u64)).into_affine();
    expect_reject("tampered H", ceremony::verify_chain(&p0, &bad_h).map(|_| ()));
    // 6. Delta replaced without a proof of knowledge (queries rescaled consistently by an unknown-to-the-chain k).
    let mut no_pok = clone(&p);
    let k = Fr::rand(&mut OsRng);
    no_pok.pk.delta_g1 = (no_pok.pk.delta_g1 * k).into_affine();
    no_pok.pk.vk.delta_g2 = (no_pok.pk.vk.delta_g2 * k).into_affine();
    let kinv = ark_ff::Field::inverse(&k).unwrap();
    for q in no_pok.pk.l_query.iter_mut().chain(no_pok.pk.h_query.iter_mut()) {
        *q = (*q * kinv).into_affine();
    }
    no_pok.contributions.last_mut().unwrap().delta_after = no_pok.pk.delta_g1;
    expect_reject("delta without proof of knowledge", ceremony::verify_chain(&p0, &no_pok).map(|_| ()));
    // 7. Parameters for another circuit (different public input structure, same phase 1).
    let mut other_r = circuit(5);
    other_r.push(Lin::var(0), Lin::one(), Lin::var(0));
    let other = ceremony::initial(&other_r, &p1).unwrap();
    expect_reject("other circuit", ceremony::verify_chain(&other, &p).map(|_| ()));
    // 8. A tampered IC point with the cs_hash kept.
    let mut bad_ic = clone(&p);
    bad_ic.pk.vk.gamma_abc_g1[1] = (bad_ic.pk.vk.gamma_abc_g1[1].into_group() + G1Projective::from(G1Affine::generator())).into_affine();
    expect_reject("tampered IC", ceremony::verify_chain(&p0, &bad_ic).map(|_| ()));
    // 9. A transcript that does not match the chain (contribution record edited).
    let mut bad_t = clone(&p);
    bad_t.contributions[2].transcript[0] ^= 1;
    expect_reject("edited transcript", ceremony::verify_chain(&p0, &bad_t).map(|_| ()));
    // 10. A step whose new contribution is honest but which rewrites an earlier record.
    let mut rewritten = clone(&steps[3]);
    rewritten.contributions[0].transcript[5] ^= 1;
    expect_reject("earlier record rewritten in a step", ceremony::verify_step(&steps[2], &rewritten).map(|_| ()));
    // 11. The same circuit's chain run under another cs_hash: every query and proof of knowledge is consistent,
    // so only the cs_hash comparison rejects it (a chain cannot be relabelled to another ceremony).
    let mut relabelled = clone(&p0);
    relabelled.cs_hash[0] ^= 1;
    let mut relabelled_steps = vec![clone(&relabelled)];
    for _ in 0..3 {
        ceremony::contribute(&mut relabelled).unwrap();
        relabelled_steps.push(clone(&relabelled));
    }
    ceremony::verify_chain(&relabelled_steps[0], &relabelled).expect("relabelled chain is internally consistent");
    expect_reject("chain under another cs_hash", ceremony::verify_chain(&p0, &relabelled).map(|_| ()));
    // 12. A step that relabels the cs_hash and adds an otherwise valid contribution.
    let mut step_relabelled = clone(&steps[2]);
    step_relabelled.cs_hash[0] ^= 1;
    ceremony::contribute(&mut step_relabelled).unwrap();
    expect_reject("step under another cs_hash", ceremony::verify_step(&steps[2], &step_relabelled).map(|_| ()));
    // 13. Round trip through the file format, then a truncated file.
    let dir = std::env::temp_dir().join(format!("nbls-ceremony-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("p3.bin");
    ceremony::write(&p, &f).unwrap();
    let back = ceremony::read(&f).unwrap();
    ceremony::verify_chain(&p0, &back).expect("round trip");
    let bytes = std::fs::read(&f).unwrap();
    std::fs::write(&f, &bytes[..bytes.len() - 1]).unwrap();
    expect_reject("truncated file", ceremony::read(&f).map(|_| ()));
    std::fs::remove_dir_all(&dir).ok();
    for line in &rejected {
        println!("rejected {line}");
    }
}

#[test]
fn corrupted_phase1_rejected() {
    let dir = std::env::var("NBLS_PHASE1_DIR").map(PathBuf::from).unwrap_or_else(|_| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("phase1")
    });
    let orig = std::fs::read(dir.join("phase1radix2m10")).expect("run scripts/fetch-phase1.sh 10");
    let tmp = std::env::temp_dir().join(format!("nbls-p1-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let f = tmp.join("phase1radix2m10");
    let g1_at = |i: usize| 96 + 96 + 192 + 96 * i;
    // a flipped byte inside a G1 coefficient: not a curve point any more
    let mut a = orig.clone();
    a[g1_at(5) + 40] ^= 1;
    std::fs::write(&f, &a).unwrap();
    assert!(Phase1::read(&f).is_err(), "flipped byte accepted");
    // a valid point moved to the wrong place: decodes, then fails the pairing checks
    let mut b = orig.clone();
    let src = b[g1_at(6)..g1_at(7)].to_vec();
    b[g1_at(5)..g1_at(6)].copy_from_slice(&src);
    std::fs::write(&f, &b).unwrap();
    let p = Phase1::read(&f).expect("still valid points");
    let e = p.check().expect_err("misplaced coefficient accepted");
    println!("misplaced coefficient rejected: {e}");
    // the last H term replaced by another H term
    let mut c = orig.clone();
    let m = 1024;
    let h_at = |i: usize| 96 + 96 + 192 + m * (96 + 192 + 96 + 96) + 96 * i;
    let src = c[h_at(10)..h_at(11)].to_vec();
    c[h_at(m - 2)..h_at(m - 1)].copy_from_slice(&src);
    std::fs::write(&f, &c).unwrap();
    let e = Phase1::read(&f).unwrap().check().expect_err("broken tau chain accepted");
    println!("broken tau chain rejected: {e}");
    std::fs::remove_dir_all(&tmp).ok();
}
