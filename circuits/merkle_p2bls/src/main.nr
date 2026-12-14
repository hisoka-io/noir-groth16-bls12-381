// A depth-32 binary Merkle inclusion proof with a Poseidon2 two-to-one compression over the BLS12-381 scalar field
// (HorizenLabs t=4 instance, in p2bls). The leaf index is bit-decomposed in circuit; the root is the public output.
fn hash2(left: Field, right: Field) -> Field {
    p2bls::permutation([left, right, 0, 0])[0]
}

fn main(leaf: Field, index: Field, siblings: [Field; 32]) -> pub Field {
    let bits: [bool; 32] = index.to_le_bits();
    let mut node = leaf;
    for i in 0..32 {
        node = if bits[i] { hash2(siblings[i], node) } else { hash2(node, siblings[i]) };
    }
    node
}
