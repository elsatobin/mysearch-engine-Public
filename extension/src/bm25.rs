/// bm25 tuning parameters
pub const K1: f64 = 1.2;
pub const B: f64 = 0.75;

/// boosting weights for different fields
pub const TITLE_BOOST: f64 = 5.0;
pub const CONTENT_BOOST: f64 = 1.0;

/// pagerank influence (logarithmic scaling to prevent domination)
/// final contribution = PAGERANK_WEIGHT * ln(1 + pagerank * PAGERANK_SCALE)
pub const PAGERANK_WEIGHT: f64 = 2.0;
pub const PAGERANK_SCALE: f64 = 1000.0;

/// minimum term length to include in search (filters noise like "c", "a")
pub const MIN_TERM_LENGTH: usize = 2;

/// boost for documents matching multiple query terms
pub const MULTI_TERM_BOOST: f64 = 1.5;

/// computes bm25 score for a single term
pub fn score_term(
    term_freq: f64,
    doc_len: i32,
    avg_doc_len: f64,
    total_docs: i64,
    docs_with_term: i64,
) -> f64 {
    if term_freq <= 0.0 || total_docs <= 0 || docs_with_term <= 0 {
        return 0.0;
    }

    let n = docs_with_term as f64;
    let total = total_docs as f64;
    let dl = doc_len as f64;

    // idf with smoothing to avoid negative scores for very common terms
    let idf = ((total - n + 0.5) / (n + 0.5) + 1.0).ln();

    // length normalization
    let length_norm = if avg_doc_len > 0.0 {
        1.0 - B + B * (dl / avg_doc_len)
    } else {
        1.0
    };

    let tf_component = (term_freq * (K1 + 1.0)) / (term_freq + K1 * length_norm);

    idf * tf_component
}

/// computes pagerank contribution with logarithmic scaling
/// prevents high-authority pages from dominating purely on links
pub fn pagerank_score(pagerank: f64) -> f64 {
    PAGERANK_WEIGHT * (1.0 + pagerank * PAGERANK_SCALE).ln()
}

/// applies multi-term boost when document matches multiple query terms
pub fn apply_coverage_boost(base_score: f64, terms_matched: usize, total_terms: usize) -> f64 {
    if total_terms <= 1 || terms_matched <= 1 {
        return base_score;
    }

    let coverage = terms_matched as f64 / total_terms as f64;
    base_score * (1.0 + (MULTI_TERM_BOOST - 1.0) * coverage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_score_positive() {
        let score = score_term(1.0, 100, 100.0, 1000, 100);
        assert!(score > 0.0);
    }

    #[test]
    fn test_score_zero_for_zero_tf() {
        let score = score_term(0.0, 100, 100.0, 1000, 100);
        assert_eq!(score, 0.0);
    }

    #[test]
    fn test_score_zero_for_empty_corpus() {
        let score = score_term(1.0, 100, 100.0, 0, 0);
        assert_eq!(score, 0.0);
    }

    #[test]
    fn test_higher_tf_higher_score() {
        let score_low = score_term(1.0, 100, 100.0, 1000, 100);
        let score_high = score_term(5.0, 100, 100.0, 1000, 100);
        assert!(score_high > score_low);
    }

    #[test]
    fn test_rarer_term_higher_score() {
        let score_common = score_term(1.0, 100, 100.0, 1000, 500);
        let score_rare = score_term(1.0, 100, 100.0, 1000, 10);
        assert!(score_rare > score_common);
    }

    #[test]
    fn test_shorter_doc_higher_score() {
        let score_short = score_term(1.0, 50, 100.0, 1000, 100);
        let score_long = score_term(1.0, 200, 100.0, 1000, 100);
        assert!(score_short > score_long);
    }

    #[test]
    fn test_pagerank_logarithmic() {
        let low = pagerank_score(0.001);
        let high = pagerank_score(0.1);
        // high pagerank should score more, but not 100x more
        assert!(high > low);
        assert!(high < low * 10.0);
    }

    #[test]
    fn test_coverage_boost() {
        let base = 10.0;
        let boosted = apply_coverage_boost(base, 3, 3);
        assert!(boosted > base);
        assert!(boosted <= base * MULTI_TERM_BOOST);
    }
}

