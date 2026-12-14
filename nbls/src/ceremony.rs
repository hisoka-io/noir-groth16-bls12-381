//! Phase-2 (circuit-specific) Groth16 ceremony on BLS12-381, over a public phase-1 file in Lagrange form.
//!
//! Ported to arkworks from ebfull/phase2 (Sean Bowe, MIT OR Apache-2.0), the tool behind the Zcash Sapling MPC, and
//! following Bowe, Gabizon and Miers, "Scalable Multi-party Computation for zk-SNARK Parameters in the Random Beacon
//! Model" (ePrint 2017/1050). Differences from phase2: the proving key uses arkworks' QAP layout (LibsnarkReduction,
//! one input-consistency row per instance variable) so ark-groth16 proves with it directly; r is derived by RFC 9380
//! hash-to-curve (WB map, SHA-256) instead of a ChaCha-seeded point; files use arkworks' uncompressed encoding.
//!
//! Phase-1 input: Zcash's `phase1radix2m{e}` files (Powers of Tau over BLS12-381, 2^e Lagrange coefficients),
//! format read from phase2's loader: alpha_g1, beta_g1, beta_g2, then m G1 coeffs, m G2 coeffs, m alpha G1 coeffs,
//! m beta G1 coeffs, m - 1 G1 h terms (tau^i (tau^m - 1)), all in the Zcash uncompressed encoding (big-endian, Fp2 as
//! c1 || c0, three flag bits in the first byte).
//!
//! The parameters start with gamma = delta = 1. Each contribution multiplies delta by a secret d and divides the H
//! and L queries by d, and publishes (delta_after, s, s^d, r^d) with r = H(transcript || s || s^d) in G2: a proof of
//! knowledge of d that is bound to the whole chain before it.

use crate::groth::Circ;
use crate::r1cs::R1cs;
use ark_bls12_381::{Bls12_381, Fq, Fq2, Fr, G1Affine, G1Projective, G2Affine, G2Projective, g2};
use ark_ec::hashing::{HashToCurve, curve_maps::wb::WBMap, map_to_curve_hasher::MapToCurveBasedHasher};
use ark_ec::pairing::Pairing;
use ark_ec::{AffineRepr, CurveGroup, VariableBaseMSM};
use ark_ff::field_hashers::DefaultFieldHasher;
use ark_ff::{Field, PrimeField, UniformRand, Zero};
use ark_groth16::{ProvingKey, VerifyingKey};
use ark_poly::{EvaluationDomain, GeneralEvaluationDomain};
use ark_relations::gr1cs::{
    ConstraintSynthesizer, ConstraintSystem, OptimizationGoal, R1CS_PREDICATE_LABEL, SynthesisMode,
};
use ark_serialize::{CanonicalDeserialize, CanonicalSerialize};
use ark_std::cfg_into_iter;
use blake2::{Blake2b512, Digest};
use rand::rngs::OsRng;
#[cfg(feature = "parallel")]
use rayon::prelude::*;

pub const R_DST: &[u8] = b"nbls-groth16-bls12-381-phase2-v1";
const MAGIC: &[u8] = b"nbls-phase2-v1\n";

pub struct Phase1 {
    pub exp: u32,
    pub alpha_g1: G1Affine,
    pub beta_g1: G1Affine,
    pub beta_g2: G2Affine,
    pub coeffs_g1: Vec<G1Affine>,
    pub coeffs_g2: Vec<G2Affine>,
    pub alpha_coeffs_g1: Vec<G1Affine>,
    pub beta_coeffs_g1: Vec<G1Affine>,
    pub h: Vec<G1Affine>,
}

fn fq_be(b: &[u8]) -> Result<Fq, String> {
    let x = Fq::from_be_bytes_mod_order(b);
    let mut back = x.into_bigint().to_bytes_be_vec();
    while back.len() < 48 {
        back.insert(0, 0);
    }
    if back != b {
        return Err("coordinate is not below the base field modulus".into());
    }
    Ok(x)
}

trait BeBytes {
    fn to_bytes_be_vec(&self) -> Vec<u8>;
}
impl<B: ark_ff::BigInteger> BeBytes for B {
    fn to_bytes_be_vec(&self) -> Vec<u8> {
        self.to_bytes_be()
    }
}

/// Zcash uncompressed G1: x || y, 48 bytes each, big-endian; top three bits of byte 0 are flags and must be clear.
fn zcash_g1(b: &[u8]) -> Result<G1Affine, String> {
    if b[0] & 0xe0 != 0 {
        return Err("G1 point has flag bits set (compressed or infinity) in a file that holds finite points".into());
    }
    let p = G1Affine::new_unchecked(fq_be(&b[..48])?, fq_be(&b[48..96])?);
    if !p.is_on_curve() || !p.is_in_correct_subgroup_assuming_on_curve() {
        return Err("G1 point is not in the prime-order subgroup".into());
    }
    Ok(p)
}

/// Zcash uncompressed G2: x.c1 || x.c0 || y.c1 || y.c0, 48 bytes each.
fn zcash_g2(b: &[u8]) -> Result<G2Affine, String> {
    if b[0] & 0xe0 != 0 {
        return Err("G2 point has flag bits set in a file that holds finite points".into());
    }
    let x = Fq2::new(fq_be(&b[48..96])?, fq_be(&b[..48])?);
    let y = Fq2::new(fq_be(&b[144..192])?, fq_be(&b[96..144])?);
    let p = G2Affine::new_unchecked(x, y);
    if !p.is_on_curve() || !p.is_in_correct_subgroup_assuming_on_curve() {
        return Err("G2 point is not in the prime-order subgroup".into());
    }
    Ok(p)
}

fn parse_many<T: Send>(
    data: &[u8],
    count: usize,
    width: usize,
    f: fn(&[u8]) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    let chunks: Vec<&[u8]> = data[..count * width].chunks(width).collect();
    cfg_into_iter!(chunks).map(f).collect()
}

impl Phase1 {
    pub fn read(path: &std::path::Path) -> Result<Phase1, String> {
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or_default();
        let exp: u32 = name
            .strip_prefix("phase1radix2m")
            .and_then(|s| s.parse().ok())
            .ok_or(format!("{name}: expected a file named phase1radix2m<exponent>"))?;
        let data = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let m = 1usize << exp;
        let want = 96 * 2 + 192 + m * (96 + 192 + 96 + 96) + (m - 1) * 96;
        if data.len() != want {
            return Err(format!("{name}: {} bytes, expected {want} for 2^{exp} coefficients", data.len()));
        }
        let mut at = 0usize;
        let mut take = |n: usize| {
            let s = &data[at..at + n];
            at += n;
            s
        };
        let alpha_g1 = zcash_g1(take(96))?;
        let beta_g1 = zcash_g1(take(96))?;
        let beta_g2 = zcash_g2(take(192))?;
        let coeffs_g1 = parse_many(take(96 * m), m, 96, zcash_g1)?;
        let coeffs_g2 = parse_many(take(192 * m), m, 192, zcash_g2)?;
        let alpha_coeffs_g1 = parse_many(take(96 * m), m, 96, zcash_g1)?;
        let beta_coeffs_g1 = parse_many(take(96 * m), m, 96, zcash_g1)?;
        let h = parse_many(take(96 * (m - 1)), m - 1, 96, zcash_g1)?;
        Ok(Phase1 { exp, alpha_g1, beta_g1, beta_g2, coeffs_g1, coeffs_g2, alpha_coeffs_g1, beta_coeffs_g1, h })
    }

    /// Pairing checks of the file's internal consistency, each batched by a random linear combination:
    /// the Lagrange coefficients sum to the generator; the G1 and G2 coefficients agree; the beta coefficients agree
    /// with beta_g2; the H terms form a tau chain whose tau is the one the Lagrange basis interpolates over
    /// arkworks' radix-2 domain (which also fixes the domain's ordering). Alpha has no G2 element in the file, so the
    /// alpha coefficients are only checked to be valid subgroup points.
    pub fn check(&self) -> Result<(), String> {
        let m = self.coeffs_g1.len();
        let g1 = G1Affine::generator();
        let g2 = G2Affine::generator();
        let sum: G1Projective = self.coeffs_g1.iter().map(|p| p.into_group()).sum();
        if sum.into_affine() != g1 {
            return Err("Lagrange coefficients do not sum to the G1 generator".into());
        }
        let rho: Vec<Fr> = (0..m).map(|_| Fr::rand(&mut OsRng)).collect();
        let c1 = G1Projective::msm(&self.coeffs_g1, &rho).map_err(|_| "msm")?;
        let c2 = G2Projective::msm(&self.coeffs_g2, &rho).map_err(|_| "msm")?;
        if !same_ratio((g1, c1.into_affine()), (g2, c2.into_affine())) {
            return Err("G1 and G2 Lagrange coefficients disagree".into());
        }
        let b1 = G1Projective::msm(&self.beta_coeffs_g1, &rho).map_err(|_| "msm")?;
        if !same_ratio((c1.into_affine(), b1.into_affine()), (g2, self.beta_g2)) {
            return Err("beta coefficients disagree with beta_g2".into());
        }
        if !same_ratio((g1, self.beta_g1), (g2, self.beta_g2)) {
            return Err("beta_g1 and beta_g2 disagree".into());
        }
        // tau in G2 from the Lagrange basis over arkworks' domain: tau = sum_j omega^j L_j(tau).
        let domain = GeneralEvaluationDomain::<Fr>::new(m).ok_or("no evaluation domain")?;
        if domain.size() != m {
            return Err("domain size mismatch".into());
        }
        let omegas: Vec<Fr> = domain.elements().collect();
        let tau_g2 = G2Projective::msm(&self.coeffs_g2, &omegas).map_err(|_| "msm")?.into_affine();
        // h_{i+1} = tau * h_i, batched
        let rho2: Vec<Fr> = (0..m - 2).map(|_| Fr::rand(&mut OsRng)).collect();
        let lo = G1Projective::msm(&self.h[..m - 2], &rho2).map_err(|_| "msm")?.into_affine();
        let hi = G1Projective::msm(&self.h[1..m - 1], &rho2).map_err(|_| "msm")?.into_affine();
        if !same_ratio((lo, hi), (g2, tau_g2)) {
            return Err("H terms do not form a tau chain over arkworks' radix-2 domain ordering".into());
        }
        // h_0 = Z(tau) G1 with Z(x) = x^m - 1: for the Lagrange polynomial at omega^0 = 1,
        // (tau - 1) L_0(tau) = Z(tau) / m, so e(L_0, tau_g2 - g2) == e(h_0 / m, g2).
        let m_inv = Fr::from(m as u64).inverse().ok_or("m is zero")?;
        let lhs_g2 = (tau_g2.into_group() - g2.into_group()).into_affine();
        let h0_m = (self.h[0] * m_inv).into_affine();
        if !same_ratio((self.coeffs_g1[0], h0_m), (g2, lhs_g2)) {
            return Err("h_0 is not the vanishing polynomial at tau".into());
        }
        Ok(())
    }
}

/// e(a.0, b.1) == e(a.1, b.0): a.1 / a.0 and b.1 / b.0 are the same scalar.
pub fn same_ratio(a: (G1Affine, G1Affine), b: (G2Affine, G2Affine)) -> bool {
    Bls12_381::pairing(a.0, b.1) == Bls12_381::pairing(a.1, b.0)
}

/// One contribution's public record.
#[derive(Clone, PartialEq, Debug, CanonicalSerialize, CanonicalDeserialize)]
pub struct Contribution {
    pub delta_after: G1Affine,
    pub s: G1Affine,
    pub s_delta: G1Affine,
    pub r_delta: G2Affine,
    pub transcript: Vec<u8>,
}

impl Contribution {
    /// BLAKE2b-512 of the record: the hash a contributor keeps to find their contribution in the final chain.
    pub fn hash(&self) -> [u8; 64] {
        let mut h = Blake2b512::new();
        h.update(bytes(self));
        h.finalize().into()
    }
}

pub struct Params {
    pub pk: ProvingKey<Bls12_381>,
    /// BLAKE2b-512 of the initial parameters (before any contribution): binds the chain to one circuit and phase 1.
    pub cs_hash: [u8; 64],
    pub contributions: Vec<Contribution>,
}

fn bytes<T: CanonicalSerialize>(x: &T) -> Vec<u8> {
    let mut v = Vec::new();
    x.serialize_uncompressed(&mut v).expect("serialize to memory");
    v
}

fn hash_to_g2(digest: &[u8]) -> Result<G2Affine, String> {
    let hasher = MapToCurveBasedHasher::<G2Projective, DefaultFieldHasher<sha2::Sha256, 128>, WBMap<g2::Config>>::new(
        R_DST,
    )
    .map_err(|e| format!("hash to curve: {e:?}"))?;
    hasher.hash(digest).map_err(|e| format!("hash to curve: {e:?}"))
}

fn transcript(cs_hash: &[u8; 64], previous: &[Contribution], s: &G1Affine, s_delta: &G1Affine) -> Vec<u8> {
    let mut h = Blake2b512::new();
    h.update(cs_hash);
    for c in previous {
        h.update(bytes(c));
    }
    h.update(bytes(s));
    h.update(bytes(s_delta));
    h.finalize().to_vec()
}

/// Synthesize `r` the way ark-groth16 does before setup and proving, and return its constraint matrices
/// (A, B, C), the number of instance variables (including the constant one) and of witness variables.
#[allow(clippy::type_complexity)]
fn matrices(r: &R1cs) -> Result<(Vec<Vec<Vec<(Fr, usize)>>>, usize, usize, usize), String> {
    let cs = ConstraintSystem::<Fr>::new_ref();
    cs.set_optimization_goal(OptimizationGoal::Constraints);
    cs.set_mode(SynthesisMode::Setup);
    Circ(r).generate_constraints(cs.clone()).map_err(|e| format!("synthesis: {e}"))?;
    cs.finalize();
    let m = cs.to_matrices().map_err(|e| format!("matrices: {e}"))?;
    let mats = m.get(R1CS_PREDICATE_LABEL).ok_or("no R1CS predicate")?.clone();
    Ok((mats, cs.num_instance_variables(), cs.num_witness_variables(), cs.num_constraints()))
}

/// Domain size ark-groth16 uses for `r`: the next power of two at or above constraints + instance variables.
pub fn domain_size(r: &R1cs) -> Result<usize, String> {
    let (_, n_inst, _, nc) = matrices(r)?;
    Ok(GeneralEvaluationDomain::<Fr>::new(nc + n_inst).ok_or("circuit too large for a radix-2 domain")?.size())
}

/// Initial parameters (gamma = delta = 1) from the phase-1 Lagrange coefficients, in arkworks' QAP layout.
pub fn initial(r: &R1cs, p1: &Phase1) -> Result<Params, String> {
    let (mats, n_inst, n_wit, nc) = matrices(r)?;
    let m = GeneralEvaluationDomain::<Fr>::new(nc + n_inst).ok_or("circuit too large")?.size();
    if m != p1.coeffs_g1.len() {
        return Err(format!(
            "circuit needs a domain of {m} (2^{}) and the phase-1 file has {} coefficients; use phase1radix2m{}",
            m.trailing_zeros(),
            p1.coeffs_g1.len(),
            m.trailing_zeros()
        ));
    }
    let nvars = n_inst + n_wit;
    let mut at: Vec<Vec<(Fr, usize)>> = vec![Vec::new(); nvars];
    let mut bt: Vec<Vec<(Fr, usize)>> = vec![Vec::new(); nvars];
    let mut ct: Vec<Vec<(Fr, usize)>> = vec![Vec::new(); nvars];
    // LibsnarkReduction: instance variable i also has coefficient 1 in A at row nc + i.
    for (i, a) in at.iter_mut().enumerate().take(n_inst) {
        a.push((Fr::from(1u64), nc + i));
    }
    for (row, ((ra, rb), rc)) in mats[0].iter().zip(&mats[1]).zip(&mats[2]).enumerate() {
        for (k, v) in ra {
            at[*v].push((*k, row));
        }
        for (k, v) in rb {
            bt[*v].push((*k, row));
        }
        for (k, v) in rc {
            ct[*v].push((*k, row));
        }
    }
    let eval_g1 = |terms: &Vec<(Fr, usize)>, basis: &[G1Affine]| -> G1Projective {
        terms.iter().map(|(k, lag)| basis[*lag] * k).sum()
    };
    let idx: Vec<usize> = (0..nvars).collect();
    let rows: Vec<(G1Affine, G1Affine, G2Affine, G1Affine)> = cfg_into_iter!(idx)
        .map(|v| {
            let a = eval_g1(&at[v], &p1.coeffs_g1);
            let b1 = eval_g1(&bt[v], &p1.coeffs_g1);
            let b2: G2Projective = bt[v].iter().map(|(k, lag)| p1.coeffs_g2[*lag] * k).sum();
            let ext = eval_g1(&at[v], &p1.beta_coeffs_g1)
                + eval_g1(&bt[v], &p1.alpha_coeffs_g1)
                + eval_g1(&ct[v], &p1.coeffs_g1);
            (a.into_affine(), b1.into_affine(), b2.into_affine(), ext.into_affine())
        })
        .collect();
    let ic: Vec<G1Affine> = rows[..n_inst].iter().map(|r| r.3).collect();
    let l: Vec<G1Affine> = rows[n_inst..].iter().map(|r| r.3).collect();
    if let Some(i) = l.iter().position(|p| p.is_zero()) {
        return Err(format!("witness variable {i} appears in no constraint (L query would be zero)"));
    }
    let vk = VerifyingKey::<Bls12_381> {
        alpha_g1: p1.alpha_g1,
        beta_g2: p1.beta_g2,
        gamma_g2: G2Affine::generator(),
        delta_g2: G2Affine::generator(),
        gamma_abc_g1: ic,
    };
    let pk = ProvingKey::<Bls12_381> {
        vk,
        beta_g1: p1.beta_g1,
        delta_g1: G1Affine::generator(),
        a_query: rows.iter().map(|r| r.0).collect(),
        b_g1_query: rows.iter().map(|r| r.1).collect(),
        b_g2_query: rows.iter().map(|r| r.2).collect(),
        h_query: p1.h.clone(),
        l_query: l,
    };
    let mut h = Blake2b512::new();
    h.update(bytes(&pk));
    Ok(Params { pk, cs_hash: h.finalize().into(), contributions: vec![] })
}

fn scale_all(points: &mut [G1Affine], k: Fr) {
    let scaled: Vec<G1Projective> = cfg_into_iter!(points.to_vec()).map(|p| p * k).collect();
    let affine = G1Projective::normalize_batch(&scaled);
    points.copy_from_slice(&affine);
}

/// Add one contribution with a fresh secret from the operating system's randomness. The secret is dropped on return.
pub fn contribute(p: &mut Params) -> Result<[u8; 64], String> {
    let d = Fr::rand(&mut OsRng);
    if d.is_zero() {
        return Err("zero secret drawn".into());
    }
    let s = G1Projective::rand(&mut OsRng).into_affine();
    let s_delta = (s * d).into_affine();
    let t = transcript(&p.cs_hash, &p.contributions, &s, &s_delta);
    let r = hash_to_g2(&t)?;
    let r_delta = (r * d).into_affine();
    let d_inv = d.inverse().ok_or("secret not invertible")?;
    scale_all(&mut p.pk.l_query, d_inv);
    scale_all(&mut p.pk.h_query, d_inv);
    p.pk.delta_g1 = (p.pk.delta_g1 * d).into_affine();
    p.pk.vk.delta_g2 = (p.pk.vk.delta_g2 * d).into_affine();
    let c = Contribution { delta_after: p.pk.delta_g1, s, s_delta, r_delta, transcript: t };
    let h = c.hash();
    p.contributions.push(c);
    Ok(h)
}

/// Random linear combination of two equal-length lists with the same coefficients.
fn merge(v1: &[G1Affine], v2: &[G1Affine]) -> Result<(G1Affine, G1Affine), String> {
    if v1.len() != v2.len() {
        return Err("query lengths differ".into());
    }
    let rho: Vec<Fr> = (0..v1.len()).map(|_| Fr::rand(&mut OsRng)).collect();
    let a = G1Projective::msm(v1, &rho).map_err(|_| "msm length")?;
    let b = G1Projective::msm(v2, &rho).map_err(|_| "msm length")?;
    Ok((a.into_affine(), b.into_affine()))
}

/// Verify a whole chain against freshly computed initial parameters for the same circuit and phase 1: every
/// circuit-fixed part unchanged, each contribution's transcript and proof of knowledge valid and linked to the
/// previous delta, and the final H and L queries equal to the initial ones divided by the final delta.
/// Returns the contribution hashes in order.
pub fn verify_chain(initial: &Params, current: &Params) -> Result<Vec<[u8; 64]>, String> {
    let (a, b) = (&initial.pk, &current.pk);
    if initial.cs_hash != current.cs_hash {
        return Err("parameters belong to another circuit or phase-1 file (cs_hash differs)".into());
    }
    if a.a_query != b.a_query || a.b_g1_query != b.b_g1_query || a.b_g2_query != b.b_g2_query {
        return Err("A or B query changed".into());
    }
    if a.vk.alpha_g1 != b.vk.alpha_g1
        || a.beta_g1 != b.beta_g1
        || a.vk.beta_g2 != b.vk.beta_g2
        || a.vk.gamma_g2 != b.vk.gamma_g2
        || a.vk.gamma_abc_g1 != b.vk.gamma_abc_g1
    {
        return Err("alpha, beta, gamma or IC changed".into());
    }
    if a.h_query.len() != b.h_query.len() || a.l_query.len() != b.l_query.len() {
        return Err("H or L query length changed".into());
    }
    let mut delta = G1Affine::generator();
    let mut hashes = Vec::new();
    for (i, c) in current.contributions.iter().enumerate() {
        let t = transcript(&current.cs_hash, &current.contributions[..i], &c.s, &c.s_delta);
        if t != c.transcript {
            return Err(format!("contribution {i}: transcript does not match the chain before it"));
        }
        if c.s.is_zero() || c.s_delta.is_zero() || c.r_delta.is_zero() || c.delta_after.is_zero() {
            return Err(format!("contribution {i}: point at infinity"));
        }
        let r = hash_to_g2(&t)?;
        if !same_ratio((c.s, c.s_delta), (r, c.r_delta)) {
            return Err(format!("contribution {i}: proof of knowledge fails"));
        }
        if !same_ratio((delta, c.delta_after), (r, c.r_delta)) {
            return Err(format!("contribution {i}: delta does not follow from the previous delta"));
        }
        delta = c.delta_after;
        hashes.push(c.hash());
    }
    if delta != b.delta_g1 {
        return Err("final delta_g1 is not the last contribution's delta".into());
    }
    if !same_ratio((G1Affine::generator(), delta), (G2Affine::generator(), b.vk.delta_g2)) {
        return Err("delta_g1 and delta_g2 disagree".into());
    }
    // H and L divided by delta: e(new, delta_g2) == e(old, g2)
    let (old_h, new_h) = merge(&a.h_query, &b.h_query)?;
    if !same_ratio((new_h, old_h), (G2Affine::generator(), b.vk.delta_g2)) {
        return Err("H query is not the initial H divided by delta".into());
    }
    let (old_l, new_l) = merge(&a.l_query, &b.l_query)?;
    if !same_ratio((new_l, old_l), (G2Affine::generator(), b.vk.delta_g2)) {
        return Err("L query is not the initial L divided by delta".into());
    }
    Ok(hashes)
}

/// Coordinator check of one step: `after` is `before` plus exactly one valid contribution built on it.
pub fn verify_step(before: &Params, after: &Params) -> Result<[u8; 64], String> {
    let (a, b) = (&before.pk, &after.pk);
    if before.cs_hash != after.cs_hash {
        return Err("parameters belong to another circuit or phase-1 file (cs_hash differs)".into());
    }
    if after.contributions.len() != before.contributions.len() + 1 {
        return Err(format!(
            "expected {} contributions after the step, found {}",
            before.contributions.len() + 1,
            after.contributions.len()
        ));
    }
    if after.contributions[..before.contributions.len()] != before.contributions[..] {
        return Err("earlier contributions differ: the new file was not built on the previous one".into());
    }
    if a.a_query != b.a_query || a.b_g1_query != b.b_g1_query || a.b_g2_query != b.b_g2_query {
        return Err("A or B query changed".into());
    }
    if a.vk.alpha_g1 != b.vk.alpha_g1
        || a.beta_g1 != b.beta_g1
        || a.vk.beta_g2 != b.vk.beta_g2
        || a.vk.gamma_g2 != b.vk.gamma_g2
        || a.vk.gamma_abc_g1 != b.vk.gamma_abc_g1
    {
        return Err("alpha, beta, gamma or IC changed".into());
    }
    let c = after.contributions.last().ok_or("no contribution")?;
    let t = transcript(&after.cs_hash, &before.contributions, &c.s, &c.s_delta);
    if t != c.transcript {
        return Err("transcript does not match the chain before it".into());
    }
    let r = hash_to_g2(&t)?;
    if !same_ratio((c.s, c.s_delta), (r, c.r_delta)) {
        return Err("proof of knowledge fails".into());
    }
    if !same_ratio((a.delta_g1, c.delta_after), (r, c.r_delta)) {
        return Err("delta does not follow from the previous delta".into());
    }
    if c.delta_after != b.delta_g1 {
        return Err("delta_g1 is not the contribution's delta".into());
    }
    if !same_ratio((G1Affine::generator(), b.delta_g1), (G2Affine::generator(), b.vk.delta_g2)) {
        return Err("delta_g1 and delta_g2 disagree".into());
    }
    let (old_h, new_h) = merge(&a.h_query, &b.h_query)?;
    if !same_ratio((new_h, old_h), (a.vk.delta_g2, b.vk.delta_g2)) {
        return Err("H query was not divided by the contribution's secret".into());
    }
    let (old_l, new_l) = merge(&a.l_query, &b.l_query)?;
    if !same_ratio((new_l, old_l), (a.vk.delta_g2, b.vk.delta_g2)) {
        return Err("L query was not divided by the contribution's secret".into());
    }
    Ok(c.hash())
}

pub fn write(p: &Params, path: &std::path::Path) -> Result<(), String> {
    let mut v = MAGIC.to_vec();
    v.extend_from_slice(&p.cs_hash);
    p.contributions.serialize_uncompressed(&mut v).map_err(|e| format!("{e}"))?;
    p.pk.serialize_uncompressed(&mut v).map_err(|e| format!("{e}"))?;
    std::fs::write(path, v).map_err(|e| format!("write {}: {e}", path.display()))
}

pub fn read(path: &std::path::Path) -> Result<Params, String> {
    let v = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    if !v.starts_with(MAGIC) || v.len() < MAGIC.len() + 64 {
        return Err(format!("{} is not an nbls phase-2 file", path.display()));
    }
    let mut cs_hash = [0u8; 64];
    cs_hash.copy_from_slice(&v[MAGIC.len()..MAGIC.len() + 64]);
    let mut rest = &v[MAGIC.len() + 64..];
    let contributions = Vec::<Contribution>::deserialize_uncompressed(&mut rest).map_err(|e| format!("{e}"))?;
    let pk = ProvingKey::<Bls12_381>::deserialize_uncompressed(&mut rest).map_err(|e| format!("{e}"))?;
    if !rest.is_empty() {
        return Err("trailing bytes after the proving key".into());
    }
    Ok(Params { pk, cs_hash, contributions })
}

pub fn hex64(h: &[u8; 64]) -> String {
    hex::encode(h)
}
