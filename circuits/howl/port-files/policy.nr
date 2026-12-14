//! Point-validation policy of the port: the compliance key enters as a preimage P0 and the circuit uses [8]P0
//! (always a prime-order Jubjub point); the authority key gets a not-small-order check in spend.rs; the other
//! switches stay off.
pub global CLEAR_KEY: bool = true;
pub global SUB_KEY: bool = false;
pub global CLEAR_AK: bool = false;
pub global SUB_AK: bool = false;
pub global SUB_CMINT: bool = false;
