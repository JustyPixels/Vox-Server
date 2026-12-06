use std::fmt;

/// Wrapper for sensitive values (passwords, tokens, verification codes, TURN secrets)
/// that prevents accidental leakage in logs or debug output.
#[derive(Clone, PartialEq, Eq)]
pub struct Redacted<T>(T);

impl<T> Redacted<T> {
    #[must_use]
    pub fn new(value: T) -> Self {
        Self(value)
    }

    #[must_use]
    pub fn expose(&self) -> &T {
        &self.0
    }
}

impl<T> fmt::Debug for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl<T> fmt::Display for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_leaks_inner_value_in_debug_or_display() {
        let secret = Redacted::new("super-secret-token-123");
        let debug_str = format!("{secret:?}");
        let display_str = format!("{secret}");

        assert_eq!(debug_str, "[REDACTED]");
        assert_eq!(display_str, "[REDACTED]");
        assert!(!debug_str.contains("super-secret"));
        assert!(!display_str.contains("super-secret"));
        assert_eq!(*secret.expose(), "super-secret-token-123");
    }
}
