//! Linear elimination keeps every public input bound. If elimination solved a linear row for a public variable,
//! that variable would leave every row, and a proof would verify for any value of that public input.

use ark_bls12_381::Fr;
use ark_ff::UniformRand;
use nbls::r1cs::{self, Lin, R1cs};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::path::PathBuf;

/// `x * x == 9` and `x + 1 == y`, with `y` public (variable 0) and `x` private (variable 1).
fn square_then_increment(y: u64, x: u64) -> R1cs {
    let mut r = R1cs::default();
    let y_id = r.new_var(Fr::from(y));
    r.num_public = 1;
    let x_id = r.new_var(Fr::from(x));
    r.push(Lin::var(x_id), Lin::var(x_id), Lin::constant(Fr::from(9u64)));
    r.push(Lin::var(x_id).plus(&Lin::one()).minus(&Lin::var(y_id)), Lin::one(), Lin::zero());
    r
}

#[test]
fn a_false_public_input_stays_unsatisfiable_after_elimination() {
    let mut r = square_then_increment(4, 3);
    assert!(r.is_satisfied());
    let elim = r1cs::eliminate_linear(&mut r, nbls::ELIM_MAX_OCCURRENCES);
    r1cs::check_publics_kept(&elim, r.num_public).expect("a public variable was eliminated");
    assert_eq!(elim.len(), 1, "the linear row is eliminated");
    assert!(r.used_vars().contains(&0), "public y appears in no row after elimination");
    // y = 11 has no witness (x would be 10, and 10 * 10 != 9): no private value may satisfy the reduced system.
    let mut forged = r.clone();
    forged.values[0] = Fr::from(11u64);
    for x in (0u64..=20).map(Fr::from).chain([-Fr::from(3u64), Fr::from(3u64)]) {
        forged.values[1] = x;
        r1cs::restore_eliminated(&mut forged.values, &elim);
        assert_eq!(forged.values[0], Fr::from(11u64), "restoring overwrote the public input");
        assert!(!forged.is_satisfied(), "y = 11 satisfies the reduced system");
    }
}

#[test]
fn random_systems_never_eliminate_a_public_variable() {
    let mut rng = StdRng::seed_from_u64(20261213);
    let mut eliminated = 0usize;
    for _ in 0..300 {
        let num_public = rng.gen_range(1..4);
        let num_vars = num_public + rng.gen_range(1..6);
        let mut r = R1cs::default();
        for _ in 0..num_vars {
            r.new_var(Fr::rand(&mut rng));
        }
        r.num_public = num_public;
        for _ in 0..rng.gen_range(1..8) {
            let mut lin = Lin::zero();
            for _ in 0..rng.gen_range(1..4) {
                lin = lin.plus(&Lin::var(rng.gen_range(0..num_vars)).scaled(Fr::rand(&mut rng)));
            }
            if rng.gen_bool(0.5) {
                let (a, b) = (rng.gen_range(0..num_vars), rng.gen_range(0..num_vars));
                r.push(Lin::var(a), Lin::var(b), lin);
            } else {
                r.push(lin, Lin::one(), Lin::zero());
            }
        }
        let elim = r1cs::eliminate_linear(&mut r, nbls::ELIM_MAX_OCCURRENCES);
        eliminated += elim.len();
        r1cs::check_publics_kept(&elim, num_public).expect("a public variable was eliminated");
    }
    assert!(eliminated > 0, "no row was eliminated: the property is vacuous");
    println!("random systems: 300, rows eliminated {eliminated}, public variables eliminated 0");
}

#[test]
fn noir_package_rejects_a_false_public_input() {
    let pkg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("circuits").join("pubelim");
    let mut b = nbls::build(&pkg, true).expect("build pubelim");
    assert_eq!(b.r1cs.num_public, 1);
    assert!(b.rows_eliminated > 0, "nothing was eliminated: the test is vacuous");
    assert_eq!(b.r1cs.values[0], Fr::from(4u64));
    b.r1cs.values[0] = Fr::from(11u64);
    assert!(!b.r1cs.is_satisfied(), "the reduced system accepts y = 11 with the honest private values");
}
