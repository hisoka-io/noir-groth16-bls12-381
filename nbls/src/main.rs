//! nbls command line. Every key it writes is a test key unless it came from `nbls ceremony`.

use ark_bls12_381::Bls12_381;
use ark_groth16::{Proof, ProvingKey, VerifyingKey};
use nbls::{export, groth, solidity};
use std::path::{Path, PathBuf};
use std::time::Instant;

const USAGE: &str = "usage:
  nbls build    <package dir> <out dir>    compile, execute Prover.toml, lower to R1CS; writes r1cs.json, witness.json, report.json
  nbls execute  <package dir>              execute Prover.toml and print inputs and return value as JSON
  nbls setup    <out dir>                  development setup from OS randomness (TEST KEY); writes pk.bin, vk.bin, vk.json
  nbls prove    <out dir>                  prove witness.json with pk.bin; writes proof.json
  nbls verify   <out dir> [proof.json]     verify with vk.bin; exit code 0 only on accept
  nbls verifier <out dir> <ContractName>   write <ContractName>.sol from vk.json
  nbls run      <package dir> <out dir>    build, setup, prove, verify and verifier in one go, with timings
  nbls difftest [<package dir> [mutations [seed]]]
                with no package: the per-opcode suite; with one: the whole-program check (one JSON line)
  nbls ceremony check-phase1 <phase1radix2mN>                 pairing checks of a phase-1 file
  nbls ceremony init       <out dir> <phase1radix2mN> <params>  initial phase-2 parameters for out/r1cs.json
  nbls ceremony contribute <params in> <params out>             add one contribution (OS randomness)
  nbls ceremony verify-step <params before> <params after>      coordinator check of one contribution
  nbls ceremony verify     <out dir> <phase1radix2mN> <params>  recompute the start and verify the whole chain
  nbls ceremony export     <out dir> <phase1radix2mN> <params>  verify, then write pk.bin, vk.bin, vk.json
set NBLS_NO_ELIM=1 to keep linear rows";

fn die(msg: impl std::fmt::Display) -> ! {
    eprintln!("nbls: {msg}");
    std::process::exit(1)
}

fn read_json(p: &Path) -> serde_json::Value {
    let s = std::fs::read_to_string(p).unwrap_or_else(|e| die(format!("read {}: {e}", p.display())));
    serde_json::from_str(&s).unwrap_or_else(|e| die(format!("parse {}: {e}", p.display())))
}

fn write_json(p: &Path, v: &serde_json::Value) {
    let s = serde_json::to_string_pretty(v).expect("json");
    std::fs::write(p, s).unwrap_or_else(|e| die(format!("write {}: {e}", p.display())));
}

fn cmd_build(pkg: &Path, out: &Path) -> serde_json::Value {
    std::fs::create_dir_all(out).unwrap_or_else(|e| die(format!("create {}: {e}", out.display())));
    let elim = std::env::var("NBLS_NO_ELIM").is_err();
    let b = nbls::build(pkg, elim).unwrap_or_else(|e| die(e));
    let source = pkg.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    write_json(&out.join("r1cs.json"), &export::r1cs_json(&b.r1cs, &source, &b.acir_witness_of_var));
    write_json(&out.join("witness.json"), &export::witness_json(&b.r1cs));
    let report = serde_json::json!({
        "package": source,
        "acir_opcodes": b.acir_opcodes,
        "r1cs_rows_lowered": b.rows_lowered,
        "linear_rows_eliminated": b.rows_eliminated,
        "r1cs_constraints": b.r1cs.rows.len(),
        "r1cs_variables": b.r1cs.values.len() + 1,
        "public_inputs": b.r1cs.num_public,
        "opcodes": b.counts.iter().map(|(k, (n, rows))| (k.clone(), serde_json::json!({"opcodes": n, "rows": rows}))).collect::<serde_json::Map<_, _>>(),
        "compile_s": b.compile_s,
        "execute_s": b.execute_s,
        "lower_s": b.lower_s,
    });
    write_json(&out.join("report.json"), &report);
    println!(
        "{source}: acir opcodes {} -> r1cs rows {} -> {} after eliminating {} linear rows; {} public inputs",
        b.acir_opcodes,
        b.rows_lowered,
        b.r1cs.rows.len(),
        b.rows_eliminated,
        b.r1cs.num_public
    );
    report
}

fn load_r1cs(out: &Path, with_witness: bool) -> nbls::r1cs::R1cs {
    let j = read_json(&out.join("r1cs.json"));
    let w = if with_witness { Some(read_json(&out.join("witness.json"))) } else { None };
    export::r1cs_from_json(&j, w.as_ref()).unwrap_or_else(|e| die(e))
}

fn cmd_setup(out: &Path) -> f64 {
    let r = load_r1cs(out, false);
    let t = Instant::now();
    let pk = groth::dev_setup(&r).unwrap_or_else(|e| die(e));
    let s = t.elapsed().as_secs_f64();
    groth::write_bin(&out.join("pk.bin"), &pk).unwrap_or_else(|e| die(e));
    groth::write_bin(&out.join("vk.bin"), &pk.vk).unwrap_or_else(|e| die(e));
    write_json(
        &out.join("vk.json"),
        &groth::vk_json(&pk.vk, "TEST KEY: single-party development setup from OS randomness, not a ceremony"),
    );
    println!("setup {s:.2}s (TEST KEY)");
    s
}

fn cmd_prove(out: &Path) -> f64 {
    let r = load_r1cs(out, true);
    if let Some(i) = r.first_unsatisfied() {
        die(format!("witness does not satisfy R1CS row {i}"));
    }
    let pk: ProvingKey<Bls12_381> = groth::read_bin(&out.join("pk.bin")).unwrap_or_else(|e| die(e));
    let t = Instant::now();
    let proof = groth::prove(&pk, &r).unwrap_or_else(|e| die(e));
    let s = t.elapsed().as_secs_f64();
    let publics = r.public_values();
    if !groth::verify(&pk.vk, &publics, &proof).unwrap_or_else(|e| die(e)) {
        die("fresh proof does not verify natively");
    }
    groth::write_bin(&out.join("proof.bin"), &proof).unwrap_or_else(|e| die(e));
    write_json(&out.join("proof.json"), &groth::proof_json(&proof, &publics));
    println!("prove {s:.2}s");
    s
}

fn cmd_verify(out: &Path, proof_path: Option<PathBuf>) -> bool {
    let vk: VerifyingKey<Bls12_381> = groth::read_bin(&out.join("vk.bin")).unwrap_or_else(|e| die(e));
    let pj = read_json(&proof_path.unwrap_or(out.join("proof.json")));
    let publics = groth::publics_from_json(&pj).unwrap_or_else(|e| die(e));
    let proof: Proof<Bls12_381> = groth::read_bin(&out.join("proof.bin")).unwrap_or_else(|e| die(e));
    let calldata = format!(
        "{}{}{}",
        groth::g1_hex(&proof.a),
        groth::g2_hex(&proof.b),
        groth::g1_hex(&proof.c)
    );
    if pj["proof"].as_str() != Some(calldata.as_str()) {
        die("proof.json does not match proof.bin");
    }
    groth::verify(&vk, &publics, &proof).unwrap_or_else(|e| die(e))
}

fn cmd_verifier(out: &Path, name: &str) {
    let vk = read_json(&out.join("vk.json"));
    let sol = solidity::verifier(&vk, name).unwrap_or_else(|e| die(e));
    let p = out.join(format!("{name}.sol"));
    std::fs::write(&p, sol).unwrap_or_else(|e| die(format!("write {}: {e}", p.display())));
    println!("wrote {}", p.display());
}

fn ceremony_start(out: &Path, phase1: &Path) -> nbls::ceremony::Params {
    use nbls::ceremony;
    let r = load_r1cs(out, false);
    let p1 = ceremony::Phase1::read(phase1).unwrap_or_else(|e| die(e));
    ceremony::initial(&r, &p1).unwrap_or_else(|e| die(e))
}

fn cmd_ceremony(a: &[String]) {
    use nbls::ceremony;
    let arg = |i: usize| a.get(i).cloned().unwrap_or_else(|| die(USAGE));
    match a.first().map(String::as_str) {
        Some("check-phase1") => {
            let t = Instant::now();
            let p1 = ceremony::Phase1::read(Path::new(&arg(1))).unwrap_or_else(|e| die(e));
            p1.check().unwrap_or_else(|e| die(e));
            println!("phase1radix2m{}: {} coefficients, every point in the subgroup, pairing checks pass ({:.1}s)", p1.exp, p1.coeffs_g1.len(), t.elapsed().as_secs_f64());
        }
        Some("init") => {
            let t = Instant::now();
            let p = ceremony_start(Path::new(&arg(1)), Path::new(&arg(2)));
            ceremony::write(&p, Path::new(&arg(3))).unwrap_or_else(|e| die(e));
            println!("initial parameters: cs_hash {} ({:.1}s)", ceremony::hex64(&p.cs_hash), t.elapsed().as_secs_f64());
        }
        Some("contribute") => {
            let t = Instant::now();
            let mut p = ceremony::read(Path::new(&arg(1))).unwrap_or_else(|e| die(e));
            let h = ceremony::contribute(&mut p).unwrap_or_else(|e| die(e));
            ceremony::write(&p, Path::new(&arg(2))).unwrap_or_else(|e| die(e));
            println!("contribution {} hash {} ({:.1}s)", p.contributions.len(), ceremony::hex64(&h), t.elapsed().as_secs_f64());
        }
        Some("verify-step") => {
            let a = ceremony::read(Path::new(&arg(1))).unwrap_or_else(|e| die(e));
            let b = ceremony::read(Path::new(&arg(2))).unwrap_or_else(|e| die(e));
            let h = ceremony::verify_step(&a, &b).unwrap_or_else(|e| die(format!("step rejected: {e}")));
            println!("step verified: contribution {} hash {}", b.contributions.len(), ceremony::hex64(&h));
        }
        Some("verify") | Some("export") => {
            let t = Instant::now();
            let start = ceremony_start(Path::new(&arg(1)), Path::new(&arg(2)));
            let p = ceremony::read(Path::new(&arg(3))).unwrap_or_else(|e| die(e));
            let hashes = ceremony::verify_chain(&start, &p).unwrap_or_else(|e| die(format!("chain rejected: {e}")));
            for (i, h) in hashes.iter().enumerate() {
                println!("contribution {}: {}", i + 1, ceremony::hex64(h));
            }
            println!("chain verified: {} contributions ({:.1}s)", hashes.len(), t.elapsed().as_secs_f64());
            if a[0] == "export" {
                if hashes.is_empty() {
                    die("refusing to export parameters with no contribution");
                }
                let out_s = arg(1);
                let out = Path::new(&out_s);
                let phase1 = Path::new(&arg(2)).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                groth::write_bin(&out.join("pk.bin"), &p.pk).unwrap_or_else(|e| die(e));
                groth::write_bin(&out.join("vk.bin"), &p.pk.vk).unwrap_or_else(|e| die(e));
                let prov = format!(
                    "TEST KEY: nbls phase-2 dry run over Zcash {phase1} with {} local contributors, cs_hash {}",
                    hashes.len(),
                    &ceremony::hex64(&p.cs_hash)[..16]
                );
                write_json(&out.join("vk.json"), &groth::vk_json(&p.pk.vk, &prov));
                println!("exported pk.bin, vk.bin, vk.json");
            }
        }
        _ => die(USAGE),
    }
}

fn contract_name(pkg: &Path) -> String {
    let base = pkg.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Circuit".into());
    let mut name = String::new();
    let mut up = true;
    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() {
            name.push(if up { ch.to_ascii_uppercase() } else { ch });
            up = false;
        } else {
            up = true;
        }
    }
    if name.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(true) {
        name.insert(0, 'C');
    }
    format!("{name}Verifier")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |i: usize| args.get(i).cloned().unwrap_or_else(|| die(USAGE));
    match args.get(1).map(String::as_str) {
        Some("build") => {
            cmd_build(Path::new(&arg(2)), Path::new(&arg(3)));
        }
        Some("execute") => {
            let pkg = PathBuf::from(arg(2));
            let program = nbls::noir::compile(&pkg).unwrap_or_else(|e| die(e));
            let prover = std::fs::read_to_string(pkg.join("Prover.toml")).unwrap_or_else(|e| die(format!("Prover.toml: {e}")));
            println!("{}", nbls::noir::execute_json(&program, &prover).unwrap_or_else(|e| die(e)));
        }
        Some("setup") => {
            cmd_setup(Path::new(&arg(2)));
        }
        Some("prove") => {
            cmd_prove(Path::new(&arg(2)));
        }
        Some("verify") => {
            let ok = cmd_verify(Path::new(&arg(2)), args.get(3).map(PathBuf::from));
            println!("verify: {}", if ok { "accept" } else { "reject" });
            std::process::exit(if ok { 0 } else { 1 });
        }
        Some("verifier") => cmd_verifier(Path::new(&arg(2)), &arg(3)),
        Some("run") => {
            let (pkg, out) = (PathBuf::from(arg(2)), PathBuf::from(arg(3)));
            let mut report = cmd_build(&pkg, &out);
            let setup_s = cmd_setup(&out);
            let prove_s = cmd_prove(&out);
            let t = Instant::now();
            let ok = cmd_verify(&out, None);
            let verify_s = t.elapsed().as_secs_f64();
            if !ok {
                die("proof rejected");
            }
            let name = contract_name(&pkg);
            cmd_verifier(&out, &name);
            report["setup_s"] = setup_s.into();
            report["prove_s"] = prove_s.into();
            report["verify_native_s"] = verify_s.into();
            report["contract"] = name.into();
            report["threads"] = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).into();
            write_json(&out.join("report.json"), &report);
            println!("verify accept");
        }
        Some("difftest") => match args.get(2) {
            None => {
                let rep = nbls::difftest::run_all(20261213, 1);
                let mut ok = true;
                for (fam, t) in &rep.families {
                    println!(
                        "{fam}: cases {} acvm-accept {} honest-agree {} searched {} exists-agree {} disagreements {}",
                        t.cases, t.acvm_accept, t.honest_agree, t.searched, t.exists_agree, t.disagreements.len()
                    );
                    ok &= t.disagreements.is_empty();
                }
                for (name, res) in &rep.unsupported {
                    println!("fail-closed {name}: {}", if res.is_ok() { "ok" } else { "WRONG" });
                    ok &= res.is_ok();
                }
                std::process::exit(if ok { 0 } else { 1 });
            }
            Some(pkg) => {
                let n = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(50);
                let seed = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(1);
                let j = nbls::difftest::program_check(Path::new(pkg), n, seed);
                println!("{}", serde_json::to_string(&j).expect("json"));
                std::process::exit(if j["status"] == "fail" { 1 } else { 0 });
            }
        },
        Some("ceremony") => cmd_ceremony(&args[2..]),
        _ => die(USAGE),
    }
}
