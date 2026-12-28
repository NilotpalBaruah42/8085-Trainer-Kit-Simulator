//! Intel 8085 flags register.
//!
//! Bit layout (as displayed in the flag register):
//!     D7 S, D6 Z, D5 0, D4 AC, D3 0, D2 P, D1 1, D0 CY

const SIGN_MASK: u8 = 0x80;
const ZERO_MASK: u8 = 0x40;
const AUX_CARRY_MASK: u8 = 0x10;
const PARITY_MASK: u8 = 0x04;
const CARRY_MASK: u8 = 0x01;
const FIXED_ONE_MASK: u8 = 0x02;
const WRITABLE_MASK: u8 = SIGN_MASK | ZERO_MASK | AUX_CARRY_MASK | PARITY_MASK | CARRY_MASK;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags {
    bits: u8,
}

impl Default for Flags {
    fn default() -> Self {
        Self {
            bits: FIXED_ONE_MASK,
        }
    }
}

impl Flags {
    #[inline]
    fn set_bit(&mut self, mask: u8, value: bool) {
        if value {
            self.bits |= mask;
        } else {
            self.bits &= !mask;
        }
    }

    #[inline]
    pub fn sign(&self) -> bool {
        self.bits & SIGN_MASK != 0
    }

    #[inline]
    pub fn set_sign(&mut self, value: bool) {
        self.set_bit(SIGN_MASK, value);
    }

    #[inline]
    pub fn zero(&self) -> bool {
        self.bits & ZERO_MASK != 0
    }

    #[inline]
    pub fn set_zero(&mut self, value: bool) {
        self.set_bit(ZERO_MASK, value);
    }

    #[inline]
    pub fn ac(&self) -> bool {
        self.bits & AUX_CARRY_MASK != 0
    }

    #[inline]
    pub fn set_ac(&mut self, value: bool) {
        self.set_bit(AUX_CARRY_MASK, value);
    }

    #[inline]
    pub fn parity(&self) -> bool {
        self.bits & PARITY_MASK != 0
    }

    #[inline]
    pub fn set_parity(&mut self, value: bool) {
        self.set_bit(PARITY_MASK, value);
    }

    #[inline]
    pub fn cy(&self) -> bool {
        self.bits & CARRY_MASK != 0
    }

    #[inline]
    pub fn set_cy(&mut self, value: bool) {
        self.set_bit(CARRY_MASK, value);
    }

    pub fn reset(&mut self) {
        self.bits = FIXED_ONE_MASK;
    }

    /// Return the flag byte with fixed bits D1=1, D5=0, D3=0.
    #[inline]
    pub fn to_byte(&self) -> u8 {
        (self.bits & WRITABLE_MASK) | FIXED_ONE_MASK
    }

    /// Load from a byte (for POP PSW) and enforce fixed bits.
    pub fn load(&mut self, value: u8) {
        self.bits = (value & WRITABLE_MASK) | FIXED_ONE_MASK;
    }

    /// Set Sign, Zero and Parity from an 8-bit result.
    #[inline]
    pub fn set_szp(&mut self, value: u8) {
        self.set_sign(value & 0x80 != 0);
        self.set_zero(value == 0);
        self.set_parity(value.count_ones() % 2 == 0);
    }

    /// Set S, Z, AC and P; the Carry flag is not changed.
    #[inline]
    pub fn set_szp_ac(&mut self, value: u8, ac: bool) {
        self.set_szp(value);
        self.set_ac(ac);
    }

    #[inline]
    pub fn set_arithmetic(&mut self, value: u8, carry: bool, ac: bool) {
        self.set_szp(value);
        self.set_ac(ac);
        self.set_cy(carry);
    }
}
