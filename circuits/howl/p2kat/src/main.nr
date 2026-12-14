fn main(x: [Field; 4]) -> pub Field {
    let out = p2bls::permutation(x);
    assert(out[0] == 0x28ff6c4edf9768c08ae26290487e93449cc8bc155fc2fad92a344adceb3ada6d);
    assert(out[3] == 0x07cfb49540ee456cce38b8a7d1a930a57ffc6660737f6589ef184c5e15334e36);
    out[1]
}
