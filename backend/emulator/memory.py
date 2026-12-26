"""64 KB byte-addressable memory for the 8085 emulator."""

MEMORY_SIZE = 0x10000


class Memory:
    """Flat 64 KB memory with 16-bit wrapping addresses."""

    def __init__(self, data=None, fill: int = 0):
        self._data = bytearray([fill & 0xFF]) * MEMORY_SIZE
        if data:
            self.load(0, data)

    def __len__(self) -> int:
        return MEMORY_SIZE

    @staticmethod
    def _addr(address: int) -> int:
        return address & 0xFFFF

    def read(self, address: int) -> int:
        return self._data[self._addr(address)]

    def write(self, address: int, value: int) -> None:
        self._data[self._addr(address)] = value & 0xFF

    def read16(self, address: int) -> int:
        """Read a little-endian 16-bit word (low byte first)."""
        address &= 0xFFFF
        return self._data[address] | (self._data[(address + 1) & 0xFFFF] << 8)

    def write16(self, address: int, value: int) -> None:
        """Write a little-endian 16-bit word (low byte first)."""
        address &= 0xFFFF
        value &= 0xFFFF
        self._data[address] = value & 0xFF
        self._data[(address + 1) & 0xFFFF] = (value >> 8) & 0xFF

    def load(self, start: int, data) -> None:
        """Load an iterable of bytes starting at a 16-bit address."""
        address = start & 0xFFFF
        for value in data:
            self._data[address] = value & 0xFF
            address = (address + 1) & 0xFFFF

    def load_dict(self, values: dict) -> None:
        for address, value in values.items():
            self.write(address, value)

    def fill(self, start: int, end: int, value: int) -> None:
        """Fill an inclusive address range (range wraps within 64 KB)."""
        start &= 0xFFFF
        end &= 0xFFFF
        value &= 0xFF
        address = start
        while True:
            self._data[address] = value
            if address == end:
                break
            address = (address + 1) & 0xFFFF

    def clear(self) -> None:
        self._data[:] = b"\x00" * MEMORY_SIZE

    def dump(self, start: int = 0, length: int = MEMORY_SIZE) -> bytes:
        start &= 0xFFFF
        if start + length <= MEMORY_SIZE:
            return bytes(self._data[start:start + length])
        out = bytearray()
        address = start
        for _ in range(length):
            out.append(self._data[address])
            address = (address + 1) & 0xFFFF
        return bytes(out)

    def window(self, base: int, rows: int = 32, row_bytes: int = 8) -> list:
        """Return rows for the frontend memory panel."""
        result = []
        for row in range(rows):
            start = (base + row * row_bytes) & 0xFFFF
            result.append({
                "addr": start,
                "bytes": [self._data[(start + i) & 0xFFFF] for i in range(row_bytes)],
            })
        return result
