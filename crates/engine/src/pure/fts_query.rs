/// Sanitizes user input for safe FTS5 query execution.
///
/// Strips or escapes SQLite FTS5 syntax characters:
/// - Colons `:`
/// - Quotes `"` and `'`
/// - Asterisks `*`
/// - Parentheses `(` and `)`
/// - Hyphens/Minus `-`
/// - Carets `^`
/// - Braces/brackets `{`, `}`, `[`, `]`
/// - Reserved boolean keywords `AND`, `OR`, `NOT`, `NEAR`
pub struct FtsQuerySanitizer;

impl FtsQuerySanitizer {
    /// Sanitizes user input into a safe FTS5 MATCH expression.
    ///
    /// Returns an empty string if the input consists only of special characters or whitespace.
    /// Tokens are converted into prefix queries (e.g., `word*`) or wrapped in quotes so that
    /// partial matching works cleanly without syntax errors.
    pub fn sanitize(input: &str) -> String {
        let cleaned: String = input
            .chars()
            .map(|c| match c {
                // Remove syntax characters that cause FTS5 parse errors
                ':' | '"' | '\'' | '*' | '(' | ')' | '-' | '^' | '{' | '}' | '[' | ']' | '?'
                | '+' | '~' => ' ',
                _ => c,
            })
            .collect();

        let terms: Vec<String> = cleaned
            .split_whitespace()
            .filter(|term| {
                let upper = term.to_uppercase();
                !matches!(upper.as_str(), "AND" | "OR" | "NOT" | "NEAR")
            })
            .map(|term| {
                if term.len() == 1 {
                    format!("\"{term}\"")
                } else {
                    format!("\"{term}\"*")
                }
            })
            .collect();

        terms.join(" ")
    }
}

/// Convenience function wrapping `FtsQuerySanitizer::sanitize`.
pub fn sanitize(input: &str) -> String {
    FtsQuerySanitizer::sanitize(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_empty_and_whitespace() {
        assert_eq!(sanitize(""), "");
        assert_eq!(sanitize("   "), "");
        assert_eq!(sanitize("\t\n"), "");
    }

    #[test]
    fn test_sanitize_single_character_tokens() {
        assert_eq!(sanitize("V"), "\"V\"");
        assert_eq!(sanitize("V Wars"), "\"V\" \"Wars\"*");
        assert_eq!(sanitize("X"), "\"X\"");
    }

    #[test]
    fn test_sanitize_plain_words() {
        assert_eq!(sanitize("doctor who"), "\"doctor\"* \"who\"*");
        assert_eq!(sanitize("Loki"), "\"Loki\"*");
    }

    #[test]
    fn test_sanitize_special_characters() {
        // Colons, quotes, asterisks, brackets, parens, hyphens
        assert_eq!(sanitize("doctor: who"), "\"doctor\"* \"who\"*");
        assert_eq!(sanitize("\"doctor\" 'who'"), "\"doctor\"* \"who\"*");
        assert_eq!(sanitize("doc*"), "\"doc\"*");
        assert_eq!(sanitize("(doctor) -who"), "\"doctor\"* \"who\"*");
        assert_eq!(
            sanitize("test^123 {abc} [xyz]"),
            "\"test\"* \"123\"* \"abc\"* \"xyz\"*"
        );
    }

    #[test]
    fn test_sanitize_boolean_keywords() {
        assert_eq!(sanitize("doctor AND who"), "\"doctor\"* \"who\"*");
        assert_eq!(
            sanitize("doctor OR who NOT dalek"),
            "\"doctor\"* \"who\"* \"dalek\"*"
        );
        assert_eq!(sanitize("NEAR"), "");
        assert_eq!(sanitize("and or not near"), "");
    }

    #[test]
    fn test_sanitize_only_special_chars() {
        assert_eq!(sanitize(":::***\"\"\"'''---()"), "");
    }
}
