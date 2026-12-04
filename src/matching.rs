//! Permission wildcards, with the PHP twin's rules (Laravel's `Str::is`).

/// Whether the granted `pattern` covers the `ability`.
///
/// `*` covers any run of characters (line breaks too), every other character only itself, and
/// case matters: `posts.*` covers `posts.edit` and `posts.comments.delete` but not `posts`, and a
/// lone `*` covers everything.
#[must_use]
pub fn wildcard_matches(pattern: &str, ability: &str) -> bool {
    if pattern == "*" || pattern == ability {
        return true;
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    // No `*` and not equal: no match.
    let [first, middle @ .., last] = parts.as_slice() else {
        return false;
    };
    let Some(mut rest) = ability.strip_prefix(first) else {
        return false;
    };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

/// The stored grants that cover `permission` without pattern matching: the permission itself,
/// `*`, and each trailing segment wildcard (`posts.*` and `posts.comments.*` for
/// `posts.comments.delete`). The permission scope looks for these; other pattern shapes
/// (`posts.*.edit`) only [`wildcard_matches`] finds.
#[must_use]
pub fn granting_patterns(permission: &str) -> Vec<String> {
    let mut patterns = vec![permission.to_owned(), "*".to_owned()];
    let segments: Vec<&str> = permission.split('.').collect();
    let mut prefix = String::new();
    for segment in segments.iter().take(segments.len().saturating_sub(1)) {
        prefix.push_str(segment);
        prefix.push('.');
        patterns.push(format!("{prefix}*"));
    }
    let mut unique: Vec<String> = Vec::with_capacity(patterns.len());
    for pattern in patterns {
        if !unique.contains(&pattern) {
            unique.push(pattern);
        }
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_matches_like_str_is() {
        assert!(wildcard_matches("*", "anything"));
        assert!(wildcard_matches("posts.*", "posts.edit"));
        assert!(!wildcard_matches("posts.*", "posts"));
        assert!(wildcard_matches("a*b*c", "abc"));
        assert!(wildcard_matches("a*b*c", "aXbYc"));
        assert!(!wildcard_matches("a*b*c", "aXbY"));
        assert!(!wildcard_matches("ab*ba", "aba"));
        assert!(wildcard_matches("**", ""));
        assert!(!wildcard_matches("x", "y"));
    }

    #[test]
    fn it_lists_the_granting_patterns() {
        assert_eq!(
            granting_patterns("posts.comments.delete"),
            ["posts.comments.delete", "*", "posts.*", "posts.comments.*"]
        );
        assert_eq!(granting_patterns("*"), ["*"]);
        assert_eq!(granting_patterns("posts"), ["posts", "*"]);
    }
}
