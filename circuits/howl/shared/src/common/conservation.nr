pub fn assert_conserved<let NIN: u32, let NOUT: u32>(
    inputs: [u128; NIN],
    outputs: [u128; NOUT],
    public_out: u128,
) {
    let mut total_in: u128 = 0;
    for i in 0..NIN {
        total_in += inputs[i];
    }
    let mut total_out: u128 = public_out;
    for i in 0..NOUT {
        total_out += outputs[i];
    }
    assert(total_in == total_out, "value not conserved");
}




