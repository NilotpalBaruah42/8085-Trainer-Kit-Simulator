"""Shared test helpers for trainer keypad sequences."""

from backend.emulator import CPU


def press(trainer, *key_ids):
    state = None
    for key in key_ids:
        state = trainer.press_key(key)
    return state


def type_hex(trainer, text):
    for ch in str(text).upper():
        trainer.press_key(ch)


def exmem_confirm(trainer, address):
    """EXMEM -> address -> NEXT, leaving the monitor at the address."""
    press(trainer, "rel")
    type_hex(trainer, f"{address:04X}")
    press(trainer, "memc")


def enter_bytes(trainer, address, values):
    """Enter bytes through EXMEM, NEXT in the documented way."""
    exmem_confirm(trainer, address)
    for value in values:
        type_hex(trainer, f"{value:02X}")
        press(trainer, "memc")


def enter_program_and_go(trainer, start, code):
    enter_bytes(trainer, start, code)
    press(trainer, "del")
    type_hex(trainer, f"{start:04X}")
    press(trainer, "fill")


def make_cpu(code, origin=0x0000):
    cpu = CPU()
    cpu.mem.load(origin, code)
    cpu.regs.pc = origin
    return cpu


def run_code(code, origin=0x0000):
    cpu = make_cpu(code, origin)
    result = cpu.run()
    return cpu, result
