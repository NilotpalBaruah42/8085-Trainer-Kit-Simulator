//! Six-digit seven-segment display model for the trainer kit.
//!
//! The display has a four-digit address/name field and a two-digit data field.
//! The frontend turns each character into its seven segments; the backend only
//! decides which characters are shown.

pub const DISPLAY_DIGITS: usize = 6;
pub const ADDRESS_DIGITS: usize = 4;
pub const DATA_DIGITS: usize = 2;

/// Characters the seven-segment renderer understands:
/// 0-9 A-F  -  blank  E r  P A S F I L H U o n d b t C
const VALID_CHARS: &str = "0123456789ABCDEF- EPrPASFILHUondbtC";

#[derive(Clone)]
pub struct TrainerDisplay {
    pub chars: Vec<char>,
    pub summary: String,
}

impl Default for TrainerDisplay {
    fn default() -> Self {
        Self::new()
    }
}

impl TrainerDisplay {
    pub fn new() -> Self {
        Self {
            chars: vec![' '; DISPLAY_DIGITS],
            summary: String::new(),
        }
    }

    fn clean(ch: char) -> char {
        if VALID_CHARS.contains(ch) {
            ch
        } else {
            ' '
        }
    }

    fn default_summary(chars: &[char]) -> String {
        let left: String = chars[..ADDRESS_DIGITS].iter().collect();
        let right: String = chars[ADDRESS_DIGITS..].iter().collect();
        format!("{} {}", left.trim(), right.trim()).trim().to_string()
    }

    /// Set all six digits from a string (right-padded with blanks).
    pub fn set_raw(&mut self, text: &str, summary: Option<&str>) {
        let chars: Vec<char> = text.chars().take(DISPLAY_DIGITS).collect();
        let mut padded = vec![' '; DISPLAY_DIGITS];
        for (i, ch) in chars.iter().enumerate() {
            padded[i] = Self::clean(*ch);
        }
        self.summary = match summary {
            Some(summary) => summary.to_string(),
            None => Self::default_summary(&padded),
        };
        self.chars = padded;
    }

    /// Show a four-character address field and two-character data field.
    pub fn show(&mut self, address: &str, data: &str, summary: Option<&str>) {
        let left_chars: Vec<char> = address.chars().collect();
        let left_start = left_chars.len().saturating_sub(ADDRESS_DIGITS);
        let left: String = left_chars[left_start..].iter().collect();
        let right_chars: Vec<char> = data.chars().collect();
        let right_start = right_chars.len().saturating_sub(DATA_DIGITS);
        let right: String = right_chars[right_start..].iter().collect();
        let combined = format!("{left:>ADDRESS_DIGITS$}{right:>DATA_DIGITS$}");
        let chars: Vec<char> = combined.chars().take(DISPLAY_DIGITS).map(Self::clean).collect();
        let mut padded = vec![' '; DISPLAY_DIGITS];
        for (i, ch) in chars.iter().enumerate() {
            padded[i] = *ch;
        }
        self.summary = match summary {
            Some(summary) => summary.to_string(),
            None => {
                let a: String = padded[..ADDRESS_DIGITS].iter().collect();
                let d: String = padded[ADDRESS_DIGITS..].iter().collect();
                format!("{} {}", a.trim(), d.trim()).trim().to_string()
            }
        };
        self.chars = padded;
    }

    pub fn clear(&mut self) {
        self.chars = vec![' '; DISPLAY_DIGITS];
        self.summary.clear();
    }

    pub fn render(&self) -> Vec<String> {
        self.chars.iter().map(|c| c.to_string()).collect()
    }
}
