// Index uniqueness under the membership proof: a (leaf, root) pair opens at one index per real inserted copy.
//
// `to_le_bits::<32>()` only stops `k` aliasing `2^32 + k`. Within 32 bits an empty level is a pass-through,
// so without more a sibling moved to another level would reproduce the root under another index, and
// `nullifier = Poseidon2(psi, leaf_index)` would give one note many nullifiers. The level absorbed into every
// node hash pins each sibling to its depth. These tests pin the property itself, not the mechanism.
use crate::{lean_imt_inclusion_proof, TREE_DEPTH};

global S: Field = 0x038682aa1cb5ae4e0a3f13da432a95c77c5c111f6f030faf9cad641ce1ed7383;
global T: Field = 0x232400b3cca0da78d26295f345d21e9bf8949238bee02b285140ebf183119982;

fn at(level: u32, sibling: Field) -> [Field; 8] {
    let mut p: [Field; 8] = [0; 8];
    p[level] = sibling;
    p
}

// One sibling relocated across every level must give a distinct root at every distinct index.
// Index 2^level is the index whose only set bit is at that level.

// Two siblings, order preserved, moved into a different pair of slots: still distinct.

// The honest interleaved-zero shape must stay provable: in a 5-leaf tree, leaf 4 has empty levels 0 and 1
// beneath a populated level 2. A rule banning a non-zero sibling after a zero would freeze that note.

// The empty-level rule still holds: a right child at an empty level is rejected.

// The depth-8 cases above are the readable form. Production spends run at TREE_DEPTH = 32, and a property
// proven only at a smaller width is exactly the "true statement about a neighbouring case" this file exists
// to avoid. So relocate across all 32 real levels too.

// The join's strict index order reads both indexes as below 2^32 because this fold decomposes the index into
// TREE_DEPTH bits. Pin that: an index of 2^32 opens nothing, so widening the fold turns this test red first.
