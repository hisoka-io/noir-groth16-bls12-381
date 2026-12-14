// The documented explicit form of `#[field(...)]`: the field's prime order, in decimal. The attribute value is parsed
// as an integer literal of the native field, so this records whether the order of either field is accepted at all.
fn main() -> pub u32 {
    by_modulus()
}

#[field(21888242871839275222246405745257275088548364400416034343698204186575808495617)]
fn by_modulus() -> u32 {
    254
}

#[field(52435875175126190479447740508185965837690552500527637822603658699938581184513)]
fn by_modulus() -> u32 {
    255
}
