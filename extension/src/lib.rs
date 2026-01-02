use pgrx::prelude::*;

pgrx::pg_module_magic!();

mod bm25;
mod cache;
mod indexer;
mod mem_index;
mod pagerank;
mod search;
mod tokenizer;

pub use cache::{search_cache_status, search_refresh_cache};
pub use indexer::{
    search_build_index, search_build_index_with_batch, search_index_new_pages, search_index_stats,
    search_recalc_doc_freqs, search_reindex_page, search_vacuum,
};
pub use mem_index::{search_mem, search_mem_reload, search_mem_stats, search_mem_timed};
pub use pagerank::{compute_pagerank, compute_pagerank_with_params, pagerank_stats};
pub use search::{search, search_config, search_explain, search_timed};

/// tokenize a query string
#[pg_extern(immutable, parallel_safe)]
fn tokenize(query: &str) -> Vec<String> {
    tokenizer::tokenize_query(query)
}

/// stem a single word
#[pg_extern(immutable, parallel_safe)]
fn stem(word: &str) -> String {
    tokenizer::stem_word(word)
}

/// compute bm25 score for a single term
#[pg_extern(immutable, parallel_safe)]
fn bm25_score(
    term_freq: f64,
    doc_len: i32,
    avg_doc_len: f64,
    total_docs: i64,
    docs_with_term: i64,
) -> f64 {
    bm25::score_term(term_freq, doc_len, avg_doc_len, total_docs, docs_with_term)
}

/// verify extension works
#[pg_extern]
fn search_hello() -> &'static str {
    "search engine extension loaded"
}

#[cfg(any(test, feature = "pg_test"))]
#[pgrx::pg_schema]
mod tests {
    use pgrx::prelude::*;

    #[pg_test]
    fn test_hello() {
        assert_eq!("search engine extension loaded", crate::search_hello());
    }

    #[pg_test]
    fn test_tokenize() {
        let tokens = crate::tokenizer::tokenize_query("Hello World! This is a TEST.");
        assert!(tokens.contains(&"hello".to_string()));
        assert!(tokens.contains(&"world".to_string()));
        assert!(tokens.contains(&"test".to_string()));
        assert!(!tokens.contains(&"this".to_string()));
        assert!(!tokens.contains(&"is".to_string()));
    }

    #[pg_test]
    fn test_stem() {
        assert_eq!(crate::tokenizer::stem_word("programming"), "programm");
        assert_eq!(crate::tokenizer::stem_word("cats"), "cat");
    }

    #[pg_test]
    fn test_bm25_score_basic() {
        let score = crate::bm25::score_term(1.0, 100, 100.0, 1000, 100);
        assert!(score > 0.0, "score should be positive");

        let score_high_tf = crate::bm25::score_term(5.0, 100, 100.0, 1000, 100);
        assert!(score_high_tf > score, "higher tf should give higher score");

        let score_rare = crate::bm25::score_term(1.0, 100, 100.0, 1000, 10);
        assert!(score_rare > score, "rarer terms should score higher");
    }

    #[pg_test]
    fn test_bm25_length_normalization() {
        let score_short = crate::bm25::score_term(1.0, 50, 100.0, 1000, 100);
        let score_long = crate::bm25::score_term(1.0, 200, 100.0, 1000, 100);
        assert!(score_short > score_long, "shorter docs should score higher");
    }

    #[pg_test]
    fn test_count_occurrences() {
        let text = "rust is a systems programming language rust is fast";
        assert_eq!(crate::tokenizer::count_term_occurrences(text, "rust"), 2);
        assert_eq!(
            crate::tokenizer::count_term_occurrences(text, "programming"),
            1
        );
    }
}

#[cfg(test)]
pub mod pg_test {
    pub fn setup(_options: Vec<&str>) {}

    pub fn postgresql_conf_options() -> Vec<&'static str> {
        vec![]
    }
}

