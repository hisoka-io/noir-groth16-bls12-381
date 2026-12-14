// Reports which `#[field(...)]` variant the compiler kept by curve name, next to the size of the field the program
// computes in. They agree only when the frontend and ACVM were built for the same field.
fn main() -> pub (u32, u64) {
    (by_name(), std::field::modulus_num_bits())
}

#[field(bn254)]
fn by_name() -> u32 {
    254
}

#[field(bls12_381)]
fn by_name() -> u32 {
    255
}
