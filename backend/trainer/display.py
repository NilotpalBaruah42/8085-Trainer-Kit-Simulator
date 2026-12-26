"""Six-digit seven-segment display model for the trainer kit.

The display has a four-digit address/name field and a two-digit data field.
The frontend turns each character into its seven segments; the backend only
decides which characters are shown.
"""

DISPLAY_DIGITS = 6
ADDRESS_DIGITS = 4
DATA_DIGITS = 2

# Characters the seven-segment renderer understands:
#   0-9 A-F  -  blank  E r  P A S F I L H U o n d b t C
VALID_CHARS = set("0123456789ABCDEF- EPrPASFILHUondbtC")


class TrainerDisplay:
    """Holds the six characters currently driven onto the LED display."""

    def __init__(self):
        self.chars = [" "] * DISPLAY_DIGITS
        self.summary = ""

    def set_raw(self, text: str, summary: str | None = None) -> None:
        """Set all six digits from a string (right-padded with blanks)."""
        text = (text or "")[:DISPLAY_DIGITS].ljust(DISPLAY_DIGITS)
        self.chars = [self._clean(ch) for ch in text]
        self.summary = summary if summary is not None else self._default_summary(self.chars)

    def show(self, address: str = "", data: str = "", summary: str | None = None) -> None:
        """Show a four-character address field and two-character data field."""
        left = (address or "")[-ADDRESS_DIGITS:].rjust(ADDRESS_DIGITS)
        right = (data or "")[-DATA_DIGITS:].rjust(DATA_DIGITS)
        chars = [self._clean(ch) for ch in (left + right)]
        self.chars = chars
        if summary is None:
            a = "".join(chars[:ADDRESS_DIGITS]).strip()
            d = "".join(chars[ADDRESS_DIGITS:]).strip()
            summary = f"{a} {d}".strip()
        self.summary = summary

    def address_field(self, text: str = "", data: str = "") -> None:
        self.show(text, data)

    def clear(self) -> None:
        self.chars = [" "] * DISPLAY_DIGITS
        self.summary = ""

    @staticmethod
    def _clean(ch: str) -> str:
        return ch if ch in VALID_CHARS else " "

    @staticmethod
    def _default_summary(chars) -> str:
        left = "".join(chars[:ADDRESS_DIGITS]).strip()
        right = "".join(chars[ADDRESS_DIGITS:]).strip()
        return f"{left} {right}".strip()

    def render(self) -> list:
        return list(self.chars)
