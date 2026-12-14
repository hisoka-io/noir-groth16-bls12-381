//! Per-opcode differential test: the lowering agrees with ACVM's `validate_witness` on every case, and on small
//! cases no auxiliary assignment rescues a witness ACVM rejects. Unsupported opcodes fail closed.

#[test]
fn lowering_agrees_with_acvm_per_opcode() {
    let seed = std::env::var("NBLS_DIFF_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(20261213u64);
    let rep = nbls::difftest::run_all(seed, 1);
    let mut bad = Vec::new();
    for (fam, t) in &rep.families {
        println!(
            "{fam}: cases {} acvm-accept {} honest-agree {} searched {} exists-agree {} disagreements {}",
            t.cases,
            t.acvm_accept,
            t.honest_agree,
            t.searched,
            t.exists_agree,
            t.disagreements.len()
        );
        assert!(t.acvm_accept > 0 && t.acvm_accept < t.cases, "{fam}: cases must include accepts and rejects");
        bad.extend(t.disagreements.iter().take(5).cloned());
    }
    for (name, res) in &rep.unsupported {
        println!("fail-closed {name}: {}", if res.is_ok() { "ok" } else { "WRONG" });
        if let Err(e) = res {
            bad.push(format!("{name}: {e}"));
        }
    }
    assert!(bad.is_empty(), "disagreements: {bad:#?}");
}
