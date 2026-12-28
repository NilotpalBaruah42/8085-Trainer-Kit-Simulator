//! Intel 8085 programmer-visible registers.

use serde_json::{json, Value};

use super::flags::Flags;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registers {
    pub a: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub flags: Flags,
    pub pc: u16,
    pub sp: u16,
}

impl Default for Registers {
    fn default() -> Self {
        Self {
            a: 0,
            b: 0,
            c: 0,
            d: 0,
            e: 0,
            h: 0,
            l: 0,
            flags: Flags::default(),
            pc: 0,
            sp: 0xFFFF,
        }
    }
}

impl Registers {
    pub fn reset(&mut self) {
        self.a = 0;
        self.b = 0;
        self.c = 0;
        self.d = 0;
        self.e = 0;
        self.h = 0;
        self.l = 0;
        self.flags.reset();
        self.pc = 0;
        self.sp = 0xFFFF;
    }

    /// 8-bit register access by 3-bit register code (B,C,D,E,H,L,M,A).
    #[inline]
    pub fn get8(&self, code: u8) -> u8 {
        match code {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => self.h,
            5 => self.l,
            6 => self.h, // M is handled by the CPU (memory at HL)
            7 => self.a,
            _ => 0,
        }
    }

    #[inline]
    pub fn set8(&mut self, code: u8, value: u8) {
        match code {
            0 => self.b = value,
            1 => self.c = value,
            2 => self.d = value,
            3 => self.e = value,
            4 => self.h = value,
            5 => self.l = value,
            7 => self.a = value,
            _ => {}
        }
    }

    #[inline]
    pub fn bc(&self) -> u16 {
        ((self.b as u16) << 8) | self.c as u16
    }

    #[inline]
    pub fn set_bc(&mut self, value: u16) {
        self.b = (value >> 8) as u8;
        self.c = value as u8;
    }

    #[inline]
    pub fn de(&self) -> u16 {
        ((self.d as u16) << 8) | self.e as u16
    }

    #[inline]
    pub fn set_de(&mut self, value: u16) {
        self.d = (value >> 8) as u8;
        self.e = value as u8;
    }

    #[inline]
    pub fn hl(&self) -> u16 {
        ((self.h as u16) << 8) | self.l as u16
    }

    #[inline]
    pub fn set_hl(&mut self, value: u16) {
        self.h = (value >> 8) as u8;
        self.l = value as u8;
    }

    /// Register pair by code: 0=BC, 1=DE, 2=HL, 3=SP.
    pub fn pair(&self, code: u8) -> u16 {
        match code & 3 {
            0 => self.bc(),
            1 => self.de(),
            2 => self.hl(),
            _ => self.sp,
        }
    }

    pub fn set_pair(&mut self, code: u8, value: u16) {
        match code & 3 {
            0 => self.set_bc(value),
            1 => self.set_de(value),
            2 => self.set_hl(value),
            _ => self.sp = value,
        }
    }

    /// PSW push/pop pair: 0=BC, 1=DE, 2=HL, 3=PSW.
    pub fn get_push_pair(&self, code: u8) -> u16 {
        match code & 3 {
            0 => self.bc(),
            1 => self.de(),
            2 => self.hl(),
            _ => ((self.a as u16) << 8) | self.flags.to_byte() as u16,
        }
    }

    pub fn set_push_pair(&mut self, code: u8, value: u16) {
        match code & 3 {
            0 => self.set_bc(value),
            1 => self.set_de(value),
            2 => self.set_hl(value),
            _ => {
                self.a = (value >> 8) as u8;
                self.flags.load(value as u8);
            }
        }
    }

    /// Register by the monitor name (A..L, F, PC, SP).
    pub fn get_named(&self, name: &str) -> Option<u16> {
        Some(match name {
            "A" => self.a as u16,
            "B" => self.b as u16,
            "C" => self.c as u16,
            "D" => self.d as u16,
            "E" => self.e as u16,
            "H" => self.h as u16,
            "L" => self.l as u16,
            "F" => self.flags.to_byte() as u16,
            "PC" => self.pc,
            "SP" => self.sp,
            _ => return None,
        })
    }

    pub fn set_named(&mut self, name: &str, value: u16) -> bool {
        match name {
            "A" => self.a = value as u8,
            "B" => self.b = value as u8,
            "C" => self.c = value as u8,
            "D" => self.d = value as u8,
            "E" => self.e = value as u8,
            "H" => self.h = value as u8,
            "L" => self.l = value as u8,
            "F" => self.flags.load(value as u8),
            "PC" => self.pc = value,
            "SP" => self.sp = value,
            _ => return false,
        }
        true
    }

    pub fn to_json(&self) -> Value {
        json!({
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
            "BC": self.bc(),
            "DE": self.de(),
            "HL": self.hl(),
            "flags": {
                "S": self.flags.sign() as u8,
                "Z": self.flags.zero() as u8,
                "AC": self.flags.ac() as u8,
                "P": self.flags.parity() as u8,
                "CY": self.flags.cy() as u8,
                "value": self.flags.to_byte(),
            },
        })
    }
}
