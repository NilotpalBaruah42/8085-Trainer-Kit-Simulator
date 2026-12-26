"""Intel 8085 flags register.

Bit layout (as displayed in the flag register):
    D7 S, D6 Z, D5 0, D4 AC, D3 0, D2 P, D1 1, D0 CY
"""

from dataclasses import dataclass

SIGN_MASK = 0x80
ZERO_MASK = 0x40
AUX_CARRY_MASK = 0x10
PARITY_MASK = 0x04
CARRY_MASK = 0x01
FIXED_ONE_MASK = 0x02
WRITABLE_MASK = SIGN_MASK | ZERO_MASK | AUX_CARRY_MASK | PARITY_MASK | CARRY_MASK


@dataclass
class Flags:
    """The five 8085 flags with helpers for correct flag updates."""

    bits: int = FIXED_ONE_MASK

    # --- individual flags -------------------------------------------------
    @property
    def sign(self) -> bool:
        return bool(self.bits & SIGN_MASK)

    @sign.setter
    def sign(self, value: bool) -> None:
        self._set_bit(SIGN_MASK, value)

    @property
    def zero(self) -> bool:
        return bool(self.bits & ZERO_MASK)

    @zero.setter
    def zero(self, value: bool) -> None:
        self._set_bit(ZERO_MASK, value)

    @property
    def ac(self) -> bool:
        return bool(self.bits & AUX_CARRY_MASK)

    @ac.setter
    def ac(self, value: bool) -> None:
        self._set_bit(AUX_CARRY_MASK, value)

    @property
    def parity(self) -> bool:
        return bool(self.bits & PARITY_MASK)

    @parity.setter
    def parity(self, value: bool) -> None:
        self._set_bit(PARITY_MASK, value)

    @property
    def cy(self) -> bool:
        return bool(self.bits & CARRY_MASK)

    @cy.setter
    def cy(self, value: bool) -> None:
        self._set_bit(CARRY_MASK, value)

    def _set_bit(self, mask: int, value: bool) -> None:
        if value:
            self.bits |= mask
        else:
            self.bits &= ~mask

    # --- whole-register helpers ------------------------------------------
    def reset(self) -> None:
        self.bits = FIXED_ONE_MASK

    def to_byte(self) -> int:
        """Return the flag byte with fixed bits D1=1, D5=0, D3=0."""
        return (self.bits & WRITABLE_MASK) | FIXED_ONE_MASK

    def load(self, value: int) -> None:
        """Load from a byte (for POP PSW) and enforce fixed bits."""
        self.bits = (value & WRITABLE_MASK) | FIXED_ONE_MASK

    def set_szp(self, value: int) -> None:
        """Set Sign, Zero and Parity from an 8-bit result."""
        value &= 0xFF
        self.sign = bool(value & 0x80)
        self.zero = value == 0
        self.parity = (value.bit_count() % 2) == 0

    def set_szp_ac(self, value: int, ac: bool) -> None:
        """Set S, Z, AC and P; the Carry flag is not changed."""
        self.set_szp(value)
        self.ac = bool(ac)

    def set_arithmetic(self, value: int, carry: bool, ac: bool) -> None:
        self.set_szp(value)
        self.ac = bool(ac)
        self.cy = bool(carry)

    def to_dict(self) -> dict:
        return {
            "S": int(self.sign),
            "Z": int(self.zero),
            "AC": int(self.ac),
            "P": int(self.parity),
            "CY": int(self.cy),
            "value": self.to_byte(),
        }
