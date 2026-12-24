use serde::{Deserialize, Serialize};

/// Integer representation of Nigerian Naira in kobo (1 NGN = 100 kobo).
/// Never uses floating-point arithmetic for ledger accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Kobo(pub i64);

impl Kobo {
    pub const ZERO: Self = Self(0);

    pub fn from_kobo(kobo: i64) -> Self {
        Self(kobo)
    }

    pub fn as_i64(self) -> i64 {
        self.0
    }

    /// Formats integer kobo as an exact NGN decimal string with 2 decimal places (e.g., 125050 -> "1250.50").
    pub fn to_ngn_string(self) -> String {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        let naira = abs / 100;
        let kobo = abs % 100;
        format!("{sign}{naira}.{kobo:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::Kobo;

    #[test]
    fn formats_ngn_exact() {
        assert_eq!(Kobo(0).to_ngn_string(), "0.00");
        assert_eq!(Kobo(5).to_ngn_string(), "0.05");
        assert_eq!(Kobo(125_050).to_ngn_string(), "1250.50");
        assert_eq!(Kobo(-25_000).to_ngn_string(), "-250.00");
    }
}
