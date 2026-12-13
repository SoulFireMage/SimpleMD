use regex::RegexBuilder;
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOptions {
    pub case_sensitive: bool,
    pub use_regex: bool,
    pub whole_word: bool,
}

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub matches: Vec<Range<usize>>,
    pub error: Option<String>,
}

fn compile_pattern(query: &str, options: SearchOptions) -> Result<regex::Regex, String> {
    let base = if options.use_regex {
        query.to_string()
    } else {
        regex::escape(query)
    };
    let pattern = if options.whole_word {
        format!(r"\b(?:{base})\b")
    } else {
        base
    };
    RegexBuilder::new(&pattern)
        .case_insensitive(!options.case_sensitive)
        .multi_line(true)
        .build()
        .map_err(|e| format!("Invalid regex: {e}"))
}

pub fn find_matches(text: &str, query: &str, options: SearchOptions) -> SearchResult {
    if query.is_empty() {
        return SearchResult {
            matches: Vec::new(),
            error: None,
        };
    }

    match compile_pattern(query, options) {
        Ok(re) => {
            let matches = re
                .find_iter(text)
                .filter(|m| m.start() < m.end())
                .map(|m| m.start()..m.end())
                .collect();
            SearchResult {
                matches,
                error: None,
            }
        }
        Err(err) => SearchResult {
            matches: Vec::new(),
            error: Some(err),
        },
    }
}

/// Computes the replacement text for a single match slice (supports `$1`, `$0` capture expansion
/// when `options.use_regex` is enabled).
pub fn expand_replacement(
    matched_slice: &str,
    query: &str,
    replacement: &str,
    options: SearchOptions,
) -> Result<String, String> {
    if !options.use_regex {
        return Ok(replacement.to_string());
    }
    let re = compile_pattern(query, options)?;
    Ok(re.replace(matched_slice, replacement).into_owned())
}

/// Replaces all occurrences in `text` and returns `(new_text, count)`.
pub fn replace_all_matches(
    text: &str,
    query: &str,
    replacement: &str,
    options: SearchOptions,
) -> Result<(String, usize), String> {
    if query.is_empty() {
        return Ok((text.to_string(), 0));
    }
    let re = compile_pattern(query, options)?;
    let count = re.find_iter(text).filter(|m| m.start() < m.end()).count();
    if count == 0 {
        return Ok((text.to_string(), 0));
    }
    let replaced = if options.use_regex {
        re.replace_all(text, replacement).into_owned()
    } else {
        re.replace_all(text, regex::NoExpand(replacement))
            .into_owned()
    };
    Ok((replaced, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_case_insensitive_and_whole_word_search() {
        let text = "Cat catalog CAT scattered";
        let res = find_matches(text, "cat", SearchOptions::default());
        assert_eq!(res.matches.len(), 4);

        let whole = find_matches(
            text,
            "cat",
            SearchOptions {
                whole_word: true,
                ..Default::default()
            },
        );
        assert_eq!(whole.matches.len(), 2);

        let sensitive = find_matches(
            text,
            "Cat",
            SearchOptions {
                case_sensitive: true,
                ..Default::default()
            },
        );
        assert_eq!(sensitive.matches.len(), 1);
    }

    #[test]
    fn regex_search_and_capture_group_replace() {
        let opts = SearchOptions {
            use_regex: true,
            ..Default::default()
        };
        let text = "item-12 and item-345";
        let res = find_matches(text, r"item-(\d+)", opts);
        assert_eq!(res.matches.len(), 2);

        let single = expand_replacement("item-12", r"item-(\d+)", "#$1", opts).unwrap();
        assert_eq!(single, "#12");

        let (all, count) = replace_all_matches(text, r"item-(\d+)", "#$1", opts).unwrap();
        assert_eq!(count, 2);
        assert_eq!(all, "#12 and #345");
    }

    #[test]
    fn invalid_regex_returns_clean_error() {
        let opts = SearchOptions {
            use_regex: true,
            ..Default::default()
        };
        let res = find_matches("hello", "[unclosed", opts);
        assert!(res.matches.is_empty());
        assert!(res.error.is_some());
    }
}
