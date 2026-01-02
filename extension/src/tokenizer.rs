use crate::bm25;

/// english stop words to filter out
pub const STOP_WORDS: &[&str] = &[
    // articles & pronouns
    "a", "an", "the", "i", "me", "my", "we", "our", "you", "your", "he", "she", "it", "its",
    "they", "them", "their", "who", "whom", "whose", "what", "which",
    // prepositions & conjunctions
    "and", "or", "but", "if", "then", "than", "so", "as", "at", "by", "for", "from", "in",
    "into", "of", "on", "to", "with", "about", "after", "before", "between", "under", "over",
    // verbs (common)
    "is", "are", "was", "were", "be", "been", "being", "have", "has", "had", "do", "does",
    "did", "will", "would", "could", "should", "may", "might", "must", "can", "shall",
    // question words & misc
    "this", "that", "these", "those", "here", "there", "when", "where", "why", "how",
    "all", "each", "every", "both", "few", "more", "most", "other", "some", "such",
    "no", "not", "only", "own", "same", "just", "also", "very", "even", "now",
    // common query words that add no search value
    "vs", "use", "using", "get", "want", "need", "like", "good", "best", "better",
];

pub fn is_stop_word(word: &str) -> bool {
    STOP_WORDS.contains(&word)
}

/// tokenizes and normalizes a query string
pub fn tokenize_query(query: &str) -> Vec<String> {
    query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .filter(|s| s.len() >= bm25::MIN_TERM_LENGTH)
        .filter(|s| !STOP_WORDS.contains(s))
        .map(|s| s.to_string())
        .collect()
}

/// tokenizes for search, returns stemmed terms
pub fn tokenize_and_stem(query: &str) -> Vec<String> {
    tokenize_query(query)
        .into_iter()
        .map(|t| stem_word(&t))
        .collect()
}

/// simple porter-style suffix stripping for english
pub fn stem_word(word: &str) -> String {
    let mut result = word.to_string();

    let suffixes = [
        ("ational", "ate"),
        ("tional", "tion"),
        ("ization", "ize"),
        ("fulness", "ful"),
        ("ousness", "ous"),
        ("iveness", "ive"),
        ("ement", ""),
        ("ment", ""),
        ("ness", ""),
        ("ance", ""),
        ("ence", ""),
        ("able", ""),
        ("ible", ""),
        ("ally", ""),
        ("tion", ""),
        ("sion", ""),
        ("ing", ""),
        ("ies", "y"),
        ("ive", ""),
        ("ful", ""),
        ("ous", ""),
        ("ess", ""),
        ("ed", ""),
        ("ly", ""),
        ("er", ""),
        ("es", ""),
        ("s", ""),
    ];

    for (suffix, replacement) in suffixes {
        if result.len() > suffix.len() + 2 && result.ends_with(suffix) {
            result = format!("{}{}", &result[..result.len() - suffix.len()], replacement);
            break;
        }
    }

    result
}

#[allow(dead_code)]
pub fn count_term_occurrences(text: &str, term: &str) -> i32 {
    if term.is_empty() || text.is_empty() {
        return 0;
    }

    let stemmed_term = stem_word(term);
    let mut count = 0;

    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        if word == term || stem_word(word) == stemmed_term {
            count += 1;
        }
    }

    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tokenize_basic() {
        let tokens = tokenize_query("Hello World!");
        assert_eq!(tokens, vec!["hello", "world"]);
    }

    #[test]
    fn test_tokenize_filters_stop_words() {
        let tokens = tokenize_query("This is a test");
        assert_eq!(tokens, vec!["test"]);
    }

    #[test]
    fn test_tokenize_filters_short_words() {
        let tokens = tokenize_query("I am ok");
        assert!(tokens.is_empty());
    }

    #[test]
    fn test_tokenize_filters_query_noise() {
        let tokens = tokenize_query("should i use c vs rust");
        // "should", "i", "use", "c", "vs" all filtered
        assert_eq!(tokens, vec!["rust"]);
    }

    #[test]
    fn test_stem_ing() {
        assert_eq!(stem_word("running"), "runn");
        assert_eq!(stem_word("programming"), "programm");
    }

    #[test]
    fn test_stem_s() {
        assert_eq!(stem_word("cats"), "cat");
        assert_eq!(stem_word("programs"), "program");
    }

    #[test]
    fn test_stem_preserves_short_words() {
        assert_eq!(stem_word("is"), "is");
        assert_eq!(stem_word("as"), "as");
    }

    #[test]
    fn test_count_exact_match() {
        let text = "rust is a systems language rust";
        assert_eq!(count_term_occurrences(text, "rust"), 2);
    }

    #[test]
    fn test_count_stemmed_match() {
        let text = "programming programs programmed";
        assert_eq!(count_term_occurrences(text, "program"), 3);
    }

    #[test]
    fn test_count_no_match() {
        let text = "hello world";
        assert_eq!(count_term_occurrences(text, "rust"), 0);
    }
}

