//! Text search helpers shared by the handlers that filter rows with `ILIKE`.

/// Escapes the characters `ILIKE` reads as wildcards, so a query typed by
/// someone matches its own text: `100%` must not list every row.
#[must_use]
pub fn escape_like(query: &str) -> String {
    let mut escaped = String::with_capacity(query.len());
    for character in query.chars() {
        if matches!(character, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::escape_like;

    #[test]
    fn keeps_a_plain_query_as_it_is() {
        assert_eq!(escape_like("poete"), "poete");
    }

    #[test]
    fn escapes_the_wildcards_of_ilike() {
        assert_eq!(escape_like("100%"), "100\\%");
        assert_eq!(escape_like("a_b"), "a\\_b");
    }

    #[test]
    fn escapes_its_own_escape_character() {
        assert_eq!(escape_like("a\\b"), "a\\\\b");
    }
}
