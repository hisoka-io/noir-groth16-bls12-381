fn main(x: Field, y: pub Field, v: u64, arr: [Field; 4], i: u32) -> pub Field {
    assert(x * x + 3 == y);
    let w = v + 7;
    assert(w as Field != 0);
    let picked = arr[i];
    assert(x.lt(y));
    picked * x + (w as Field)
}
