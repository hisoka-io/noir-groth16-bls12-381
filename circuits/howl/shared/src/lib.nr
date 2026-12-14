mod common;
mod index_uniqueness;
pub mod context;
pub mod grumpkin;
pub mod policy;
pub mod keys;
pub mod keystore;
pub mod message;
pub mod mint;
pub mod note;
pub mod rule;
pub mod sponge;
pub mod spend;
pub mod tags;

pub use common::conservation;


pub global TREE_DEPTH: u32 = 32;

pub fn lean_imt_inclusion_proof<let MAX_DEPTH: u32>(
    leaf: Field,
    leaf_index: Field,
    siblings: [Field; MAX_DEPTH],
) -> Field {
    let path_bits: [bool; MAX_DEPTH] = leaf_index.to_le_bits();
    let mut current = leaf;

    for i in 0..MAX_DEPTH {
        let sibling = siblings[i];
        if sibling != 0 {
            let path_bit = path_bits[i] as Field;
            let left = current + path_bit * (sibling - current);
            let right = current + sibling - left;

            current = crate::sponge::hash(0, [left, right, i as Field]);
        } else {
            assert(!path_bits[i], "non-canonical leaf index: right child at empty level");
        }
    }
    current
}


// Depth 32 is frozen: it must match the on-chain MERKLE_TREE_DEPTH and the TS LeanIMT default.

// Vectors generated from the TS LeanIMT reference; Solidity<->TS parity runs in CI in evm-contracts
// `merkle-tree.test.ts` and `adversarial/MerkleFrontierDifferential.test.ts`.
