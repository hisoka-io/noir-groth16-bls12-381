//! The rule slot: conditions_hash = H_RULE([kind, w0, ..., w7]) with the RULE tag in the capacity word and unused
//! words 0, so one rule has one hash. Kind numbers are provisional until the first rule circuit ships, and a number
//! is never reused. Every circuit here asserts conditions_hash == 0 at mint and at spend, so no rule note can exist
//! before a circuit that enforces its kind.
use crate::context;
use crate::sponge;
use crate::tags;

pub global RULE_WORDS: u32 = 8;

pub global KIND_TIMELOCK: Field = 1;
pub global KIND_HTLC: Field = 2;
pub global KIND_INHERIT: Field = 3;
pub global KIND_CLAWBACK: Field = 4;
pub global KIND_VESTING: Field = 5;
pub global KIND_POLICY: Field = 6;
pub global KIND_CIRCLE: Field = 7;
pub global KIND_ESCROW: Field = 8;
pub global KIND_ORDER: Field = 9;
pub global KIND_ALL_OF: Field = 12;

// What a spend of a rule note must do with the rule in its outputs. Consumed: each output carries no rule or one the
// spending circuit may mint. Kept: every output to the same owner keeps the same rule. Updated: the remainder keeps
// the rule with updated words. Per part: each part of a combined rule carries its own way.
pub global CARRY_CONSUMED: u8 = 1;
pub global CARRY_KEPT: u8 = 2;
pub global CARRY_UPDATED: u8 = 3;
pub global CARRY_PER_PART: u8 = 4;

pub fn carry(kind: Field) -> u8 {
    let mut found = 0;
    for i in 0..KINDS.len() {
        if KINDS[i] == kind {
            found = CARRIES[i];
        }
    }
    assert(found != 0, "rule kind is not in the registry");
    found
}

pub fn rule_hash(kind: Field, words: [Field; RULE_WORDS]) -> Field {
    sponge::hash(
        tags::RULE,
        [kind, words[0], words[1], words[2], words[3], words[4], words[5], words[6], words[7]],
    )
}

global KINDS: [Field; 10] = [
    KIND_TIMELOCK,
    KIND_HTLC,
    KIND_INHERIT,
    KIND_CLAWBACK,
    KIND_VESTING,
    KIND_POLICY,
    KIND_CIRCLE,
    KIND_ESCROW,
    KIND_ORDER,
    KIND_ALL_OF,
];

// Carry rule of each kind, in KINDS order. Same table in wallets rule.ts.
global CARRIES: [u8; 10] = [
    CARRY_CONSUMED,
    CARRY_CONSUMED,
    CARRY_CONSUMED,
    CARRY_CONSUMED,
    CARRY_UPDATED,
    CARRY_KEPT,
    CARRY_KEPT,
    CARRY_CONSUMED,
    CARRY_UPDATED,
    CARRY_PER_PART,
];

// TIMELOCK words [T_abs, delta], the rest zero. The lock opens once the proof time reaches T_abs and, when delta is
// non-zero, once the root the note is proven under is delta old by the pool's stamp: that root already held the note,
// so the note is at least delta old. A root time of 0 never opens a relative lock. Rule circuits run under the pool's
// proof-time window (never after the block), so "now" here is never ahead of the chain.
pub fn assert_timelock_words(words: [Field; RULE_WORDS]) {
    for i in 2..RULE_WORDS {
        assert(words[i] == 0, "timelock words past delta must be zero");
    }
    words[0].assert_max_bit_size::<64>();
    words[1].assert_max_bit_size::<64>();
}

pub fn assert_timelock_open(words: [Field; RULE_WORDS], time_word: Field) {
    assert_timelock_words(words);
    let (now, root_time) = context::split_time_word(time_word);
    assert(now >= words[0] as u64, "timelock not reached");
    if words[1] != 0 {
        assert(root_time != 0, "a relative timelock needs a stamped root");
        assert(
            now as u128 >= root_time as u128 + words[1] as u128,
            "relative timelock not reached",
        );
    }
}

// A timelock until 1,900,000,000, an HTLC (hashlock 0x0a, refund key x 0x0b, timeout 1,900,000,000) and an escrow
// with all eight words set, so every word position is pinned. Same vectors in wallets rule.test.ts and evm
// note-lib.test.ts.

// Every kind gives a non-zero slot even with all words zero, so the conditions_hash == 0 asserts refuse every one,
// and no two kinds share a slot.

global KAT_TIMELOCK: Field = 0x1403beee5af1d04509a9463e56d956a64b11b420d52cff8e062410828d6ccc29;
global KAT_FULL_WIDTH: Field = 0x266d1d0f3e6f9cb0c7d9c32a2504ea7b38a9d9690d73953a5570bd0ca557eae0;
global KAT_HTLC: Field = 0x2f25c6e44f5f27a145c49a310c0bec9db620a0502bb332716b11f9c5375811e7;

// A kind number, once shipped, is never reused: a changed meaning takes a new number. Same pins in wallets rule.test.ts.



// now 1,900,000,000 over a root stamped an hour earlier (context KAT).
global NOW: Field = 1900000000;
global ROOT_TIME: Field = 1900000000 - 3600;

fn time_word(now: Field, root_time: Field) -> Field {
    now + root_time * sponge::TWO_POW_64
}

fn timelock(t_abs: Field, delta: Field) -> [Field; RULE_WORDS] {
    [t_abs, delta, 0, 0, 0, 0, 0, 0]
}






