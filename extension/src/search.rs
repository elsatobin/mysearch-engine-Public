/// search using precomputed inverted index
///
/// single query architecture for speed:
/// one join fetches postings, doc stats, and metadata
/// scoring entirely in rust with coverage boost for multi term matches

use pgrx::prelude::*;
use std::collections::HashMap;

use crate::bm25;
use crate::cache;
use crate::tokenizer;

/// candidate document with all data needed for scoring
struct Candidate {
    page_id: i64,
    url: String,
    title: String,
    excerpt: String,
    title_len: i32,
    content_len: i32,
    pagerank: f64,
    term_hits: Vec<TermHit>,
}

struct TermHit {
    term_id: i32,
    title_tf: i16,
    content_tf: i16,
    doc_freq: i64,
}

/// fetches all candidate documents in a single query
fn fetch_candidates(stemmed_terms: &[String]) -> (Vec<Candidate>, usize) {
    if stemmed_terms.is_empty() {
        return (Vec::new(), 0);
    }

    let term_list: String = stemmed_terms
        .iter()
        .map(|t| format!("'{}'", t.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(",");

    let sql = format!(
        r#"
        WITH query_terms AS (
            SELECT id AS term_id, term, doc_freq
            FROM search_terms
            WHERE term IN ({term_list})
        ),
        matching_docs AS (
            SELECT DISTINCT sp.page_id
            FROM search_postings sp
            JOIN query_terms qt ON sp.term_id = qt.term_id
        )
        SELECT
            p.id AS page_id,
            COALESCE(p.url, '') AS url,
            COALESCE(p.title, '') AS title,
            COALESCE(p.excerpt, LEFT(p.content, 200), '') AS excerpt,
            COALESCE(sd.title_len, 0) AS title_len,
            COALESCE(sd.content_len, 0) AS content_len,
            COALESCE(p.pagerank, 0)::float8 AS pagerank,
            sp.term_id,
            sp.title_tf,
            sp.content_tf,
            qt.doc_freq
        FROM matching_docs md
        JOIN pages p ON p.id = md.page_id
        LEFT JOIN search_doc_stats sd ON sd.page_id = p.id
        JOIN search_postings sp ON sp.page_id = p.id
        JOIN query_terms qt ON qt.term_id = sp.term_id
        ORDER BY p.id
        "#,
        term_list = term_list
    );

    let total_terms = stemmed_terms.len();
    let mut candidates: HashMap<i64, Candidate> = HashMap::new();

    Spi::connect(|client| {
        let result = client.select(&sql, None, &[]);
        if let Ok(table) = result {
            for row in table {
                let page_id: Option<i64> = row.get_by_name("page_id").ok().flatten();
                let url: Option<String> = row.get_by_name("url").ok().flatten();
                let title: Option<String> = row.get_by_name("title").ok().flatten();
                let excerpt: Option<String> = row.get_by_name("excerpt").ok().flatten();
                let title_len: Option<i32> = row.get_by_name("title_len").ok().flatten();
                let content_len: Option<i32> = row.get_by_name("content_len").ok().flatten();
                let pagerank: Option<f64> = row.get_by_name("pagerank").ok().flatten();
                let term_id: Option<i32> = row.get_by_name("term_id").ok().flatten();
                let title_tf: Option<i16> = row.get_by_name("title_tf").ok().flatten();
                let content_tf: Option<i16> = row.get_by_name("content_tf").ok().flatten();
                let doc_freq: Option<i64> = row.get_by_name("doc_freq").ok().flatten();

                if let (Some(pid), Some(tid)) = (page_id, term_id) {
                    let hit = TermHit {
                        term_id: tid,
                        title_tf: title_tf.unwrap_or(0),
                        content_tf: content_tf.unwrap_or(0),
                        doc_freq: doc_freq.unwrap_or(1),
                    };

                    candidates
                        .entry(pid)
                        .and_modify(|c| c.term_hits.push(hit.clone()))
                        .or_insert_with(|| Candidate {
                            page_id: pid,
                            url: url.clone().unwrap_or_default(),
                            title: title.clone().unwrap_or_default(),
                            excerpt: excerpt.clone().unwrap_or_default(),
                            title_len: title_len.unwrap_or(0),
                            content_len: content_len.unwrap_or(0),
                            pagerank: pagerank.unwrap_or(0.0),
                            term_hits: vec![hit],
                        });
                }
            }
        }
    });

    (candidates.into_values().collect(), total_terms)
}

impl Clone for TermHit {
    fn clone(&self) -> Self {
        TermHit {
            term_id: self.term_id,
            title_tf: self.title_tf,
            content_tf: self.content_tf,
            doc_freq: self.doc_freq,
        }
    }
}

/// scores a candidate document
fn score_candidate(candidate: &Candidate, total_terms: usize, stats: &(i64, f64, f64)) -> f64 {
    let (total_docs, avg_title_len, avg_content_len) = *stats;

    if total_docs == 0 {
        return 0.0;
    }

    let mut bm25_score = 0.0;

    for hit in &candidate.term_hits {
        if hit.title_tf > 0 {
            let score = bm25::score_term(
                hit.title_tf as f64,
                candidate.title_len,
                avg_title_len,
                total_docs,
                hit.doc_freq,
            );
            bm25_score += bm25::TITLE_BOOST * score;
        }

        if hit.content_tf > 0 {
            let score = bm25::score_term(
                hit.content_tf as f64,
                candidate.content_len,
                avg_content_len,
                total_docs,
                hit.doc_freq,
            );
            bm25_score += bm25::CONTENT_BOOST * score;
        }
    }

    let terms_matched = candidate.term_hits.len();
    let boosted_bm25 = bm25::apply_coverage_boost(bm25_score, terms_matched, total_terms);

    let pr_score = bm25::pagerank_score(candidate.pagerank);

    boosted_bm25 + pr_score
}

/// search for pages matching query
#[pg_extern]
pub fn search(
    query: &str,
    result_limit: i32,
) -> TableIterator<
    'static,
    (
        pgrx::name!(page_id, i64),
        pgrx::name!(url, String),
        pgrx::name!(title, String),
        pgrx::name!(excerpt, String),
        pgrx::name!(score, f64),
    ),
> {
    let limit = if result_limit <= 0 { 10 } else { result_limit } as usize;

    let stemmed_terms = tokenizer::tokenize_and_stem(query);
    if stemmed_terms.is_empty() {
        return TableIterator::new(Vec::new());
    }

    let stats = cache::get_cached_stats();
    if stats.0 == 0 {
        return TableIterator::new(Vec::new());
    }

    let (candidates, total_terms) = fetch_candidates(&stemmed_terms);
    if candidates.is_empty() {
        return TableIterator::new(Vec::new());
    }

    let mut scored: Vec<(i64, String, String, String, f64)> = candidates
        .iter()
        .map(|c| {
            let score = score_candidate(c, total_terms, &stats);
            (
                c.page_id,
                c.url.clone(),
                c.title.clone(),
                c.excerpt.clone(),
                score,
            )
        })
        .filter(|(_, _, _, _, s)| *s > 0.0)
        .collect();

    scored.sort_by(|a, b| b.4.partial_cmp(&a.4).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(limit);

    TableIterator::new(scored)
}

/// search with timing
#[pg_extern]
pub fn search_timed(
    query: &str,
    result_limit: i32,
) -> TableIterator<
    'static,
    (
        pgrx::name!(page_id, i64),
        pgrx::name!(url, String),
        pgrx::name!(title, String),
        pgrx::name!(excerpt, String),
        pgrx::name!(score, f64),
        pgrx::name!(search_time_us, i64),
    ),
> {
    let start = std::time::Instant::now();
    let limit = if result_limit <= 0 { 10 } else { result_limit } as usize;

    let stemmed_terms = tokenizer::tokenize_and_stem(query);
    if stemmed_terms.is_empty() {
        let elapsed = start.elapsed().as_micros() as i64;
        return TableIterator::new(vec![(
            0i64,
            String::new(),
            "no terms after filtering".to_string(),
            String::new(),
            0.0f64,
            elapsed,
        )]);
    }

    let stats = cache::get_cached_stats();
    if stats.0 == 0 {
        let elapsed = start.elapsed().as_micros() as i64;
        return TableIterator::new(vec![(
            0i64,
            String::new(),
            "empty index".to_string(),
            String::new(),
            0.0f64,
            elapsed,
        )]);
    }

    let (candidates, total_terms) = fetch_candidates(&stemmed_terms);
    if candidates.is_empty() {
        let elapsed = start.elapsed().as_micros() as i64;
        return TableIterator::new(vec![(
            0i64,
            String::new(),
            "no matches".to_string(),
            String::new(),
            0.0f64,
            elapsed,
        )]);
    }

    let mut scored: Vec<(i64, String, String, String, f64, i64)> = candidates
        .iter()
        .map(|c| {
            let score = score_candidate(c, total_terms, &stats);
            (
                c.page_id,
                c.url.clone(),
                c.title.clone(),
                c.excerpt.clone(),
                score,
                0i64,
            )
        })
        .filter(|(_, _, _, _, s, _)| *s > 0.0)
        .collect();

    scored.sort_by(|a, b| b.4.partial_cmp(&a.4).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(limit);

    let elapsed = start.elapsed().as_micros() as i64;
    for item in &mut scored {
        item.5 = elapsed;
    }

    TableIterator::new(scored)
}

/// shows how a query is processed
#[pg_extern]
pub fn search_explain(
    query: &str,
) -> TableIterator<
    'static,
    (
        pgrx::name!(step, String),
        pgrx::name!(detail, String),
    ),
> {
    let mut steps = Vec::new();

    steps.push(("input".to_string(), query.to_string()));

    let tokens = tokenizer::tokenize_query(query);
    steps.push(("tokens".to_string(), format!("{:?}", tokens)));

    let stemmed = tokenizer::tokenize_and_stem(query);
    steps.push(("stemmed".to_string(), format!("{:?}", stemmed)));

    if stemmed.is_empty() {
        steps.push(("warning".to_string(), "all terms filtered out".to_string()));
        return TableIterator::new(steps);
    }

    let term_list: String = stemmed
        .iter()
        .map(|t| format!("'{}'", t.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(",");

    Spi::connect(|client| {
        let sql = format!(
            "SELECT term, doc_freq FROM search_terms WHERE term IN ({})",
            term_list
        );
        let result = client.select(&sql, None, &[]);
        if let Ok(table) = result {
            for row in table {
                let term: Option<String> = row.get_by_name("term").ok().flatten();
                let df: Option<i64> = row.get_by_name("doc_freq").ok().flatten();
                if let (Some(t), Some(d)) = (term, df) {
                    steps.push((format!("term[{}]", t), format!("df={}", d)));
                }
            }
        }
    });

    let (total_docs, avg_title, avg_content) = cache::get_cached_stats();
    steps.push(("total_docs".to_string(), total_docs.to_string()));
    steps.push(("avg_title_len".to_string(), format!("{:.1}", avg_title)));
    steps.push(("avg_content_len".to_string(), format!("{:.1}", avg_content)));

    steps.push(("k1".to_string(), format!("{}", bm25::K1)));
    steps.push(("b".to_string(), format!("{}", bm25::B)));
    steps.push(("title_boost".to_string(), format!("{}", bm25::TITLE_BOOST)));
    steps.push(("pagerank_weight".to_string(), format!("{}", bm25::PAGERANK_WEIGHT)));

    TableIterator::new(steps)
}

/// returns bm25 tuning parameters
#[pg_extern]
pub fn search_config() -> TableIterator<
    'static,
    (
        pgrx::name!(param_name, String),
        pgrx::name!(param_value, f64),
    ),
> {
    TableIterator::new(vec![
        ("k1".to_string(), bm25::K1),
        ("b".to_string(), bm25::B),
        ("title_boost".to_string(), bm25::TITLE_BOOST),
        ("content_boost".to_string(), bm25::CONTENT_BOOST),
        ("pagerank_weight".to_string(), bm25::PAGERANK_WEIGHT),
        ("pagerank_scale".to_string(), bm25::PAGERANK_SCALE),
        ("multi_term_boost".to_string(), bm25::MULTI_TERM_BOOST),
        ("min_term_length".to_string(), bm25::MIN_TERM_LENGTH as f64),
    ])
}

