"""Intel 8085 programmer-visible registers."""

from dataclasses import dataclass, field

from .flags import Flags


@dataclass
class Registers:
    a: int = 0
    b: int = 0
    c: int = 0
    d: int = 0
    e: int = 0
    h: int = 0
    l: int = 0
    flags: Flags = field(default_factory=Flags)
    pc: int = 0
    sp: int = 0xFFFF

    def reset(self) -> None:
        self.a = self.b = self.c = self.d = self.e = self.h = self.l = 0
        self.flags.reset()
        self.pc = 0
        self.sp = 0xFFFF

    # --- 8-bit register access -------------------------------------------
    def get8(self, name: str) -> int:
        return getattr(self, name.lower())

    def set8(self, name: str, value: int) -> None:
        setattr(self, name.lower(), value & 0xFF)

    # --- 16-bit register pairs -------------------------------------------
    @property
    def bc(self) -> int:
        return (self.b << 8) | self.c

    @bc.setter
    def bc(self, value: int) -> None:
        value &= 0xFFFF
        self.b = value >> 8
        self.c = value & 0xFF

    @property
    def de(self) -> int:
        return (self.d << 8) | self.e

    @de.setter
    def de(self, value: int) -> None:
        value &= 0xFFFF
        self.d = value >> 8
        self.e = value & 0xFF

    @property
    def hl(self) -> int:
        return (self.h << 8) | self.l

    @hl.setter
    def hl(self, value: int) -> None:
        value &= 0xFFFF
        self.h = value >> 8
        self.l = value & 0xFF

    def get_pair(self, name: str) -> int:
        key = name.upper()
        if key == "PSW":
            return (self.a << 8) | self.flags.to_byte()
        return getattr(self, key.lower())

    def set_pair(self, name: str, value: int) -> None:
        key = name.upper()
        value &= 0xFFFF
        if key == "PSW":
            self.a = value >> 8
            self.flags.load(value & 0xFF)
        else:
            setattr(self, key.lower(), value)

    def to_dict(self) -> dict:
        return {
            "A": self.a,
            "B": self.b,
            "C": self.c,
            "D": self.d,
            "E": self.e,
            "H": self.h,
            "L": self.l,
            "F": self.flags.to_byte(),
            "PC": self.pc,
            "SP": self.sp,
            "BC": self.bc,
            "DE": self.de,
            "HL": self.hl,
            "flags": self.flags.to_dict(),
        }
