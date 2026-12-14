//! The context words every spend statement carries outside bound_params_hash, which no circuit can open: the time
//! word, the hook root and, on withdraw, the recipient. Plain circuits take them as public inputs and leave them to
//! the pool's checks; a rule circuit reads them through this module.
//!
//! time = now + root_time * 2^64, both below 2^64: `now` is the proof time the keystore window accepts (up to 15
//! minutes ahead of the block; a rule id's window keeps it at or before the block), `root_time` the pool's stamp of the
//! proof's root, a past time that is never 0 for a root the pool knows.
use crate::sponge::TWO_POW_64;

pub fn split_time_word(time: Field) -> (u64, u64) {
    // Below 2^128, the low 64 bits are now and the exact quotient by 2^64 is root_time, which then fits u64.
    time.assert_max_bit_size::<128>();
    let now = time as u64;
    let root_time = (time - now as Field) / TWO_POW_64;
    (now, root_time as u64)
}

// Same literal in wallets bound.test.ts and evm note-lib.test.ts: now 1,900,000,000, root time one hour earlier.
global KAT_TIME_WORD: Field = 0x713fa4f000000000713fb300;


