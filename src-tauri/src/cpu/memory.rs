//! 64 KB byte-addressable memory with 16-bit wrapping addresses.

pub const MEMORY_SIZE: usize = 0x10000;

#[derive(Clone)]
pub struct Memory {
    data: Box<[u8; MEMORY_SIZE]>,
}

impl Default for Memory {
    fn default() -> Self {
        Self::new()
    }
}

impl Memory {
    pub fn new() -> Self {
        Self {
            data: Box::new([0u8; MEMORY_SIZE]),
        }
    }

    #[inline]
    pub fn read(&self, address: u16) -> u8 {
        self.data[address as usize]
    }

    #[inline]
    pub fn write(&mut self, address: u16, value: u8) {
        self.data[address as usize] = value;
    }

    /// Read a little-endian 16-bit word (low byte first).
    #[inline]
    pub fn read16(&self, address: u16) -> u16 {
        let low = self.data[address as usize] as u16;
        let high = self.data[address.wrapping_add(1) as usize] as u16;
        low | (high << 8)
    }

    /// Write a little-endian 16-bit word (low byte first).
    #[inline]
    pub fn write16(&mut self, address: u16, value: u16) {
        self.data[address as usize] = value as u8;
        self.data[address.wrapping_add(1) as usize] = (value >> 8) as u8;
    }

    /// Load bytes starting at a 16-bit address. Addresses wrap around.
    pub fn load(&mut self, start: u16, bytes: &[u8]) {
        let mut address = start;
        for &value in bytes {
            self.data[address as usize] = value;
            address = address.wrapping_add(1);
        }
    }

    /// Fill an inclusive address range. Range wraps within 64 KB.
    pub fn fill(&mut self, start: u16, end: u16, value: u8) {
        let mut address = start;
        loop {
            self.data[address as usize] = value;
            if address == end {
                break;
            }
            address = address.wrapping_add(1);
        }
    }

    pub fn clear(&mut self) {
        self.data.fill(0);
    }

    pub fn dump(&self, start: u16, length: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(length);
        let mut address = start;
        for _ in 0..length {
            out.push(self.data[address as usize]);
            address = address.wrapping_add(1);
        }
        out
    }

    /// Rows for the memory window (used by the state snapshot).
    pub fn window(&self, base: u16, rows: usize, row_bytes: usize) -> Vec<(u16, Vec<u8>)> {
        let mut result = Vec::with_capacity(rows);
        for row in 0..rows {
            let start = base.wrapping_add((row * row_bytes) as u16);
            let mut bytes = Vec::with_capacity(row_bytes);
            for i in 0..row_bytes {
                bytes.push(self.data[start.wrapping_add(i as u16) as usize]);
            }
            result.push((start, bytes));
        }
        result
    }
}
