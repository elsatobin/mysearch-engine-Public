/// in-memory inverted index for sub-millisecond search
///
/// loads entire index into rust memory, eliminating spi overhead
/// all lookups are pure rust hashmap operations

use pgrx::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;

use crate::bm25;
use crate::tokenizer;

/// term entry in the in-memory index
#[derive(Clone)]
struct TermEntry {
    doc_freq: i64,
    postings: Vec<Posting>,
}

#[derive(Clone)]
struct Posting {
    page_id: i64,
    title_tf: i16,
    content_tf: i16,
}

/// document metadata
#[derive(Clone)]
struct DocMeta {
    url: String,
    title: String,
    excerpt: String,
    title_len: i32,
    content_len: i32,
    pagerank: f64,
}

/// corpus statistics
#[derive(Clone, Default)]
struct CorpusStats {
    total_docs: i64,
    avg_title_len: f64,
    avg_content_len: f64,
}

/// the full in-memory index
struct MemIndex {
    terms: HashMap<String, TermEntry>,
    docs: HashMap<i64, DocMeta>,
    stats: CorpusStats,
    loaded: bool,
}

impl Default for MemIndex {
    fn default() -> Self {
        Self {
            terms: HashMap::new(),
            docs: HashMap::new(),
            stats: CorpusStats::default(),
            loaded: false,
        }
    }
}

thread_local! {
    static INDEX: RefCell<MemIndex> = RefCell::new(MemIndex::default());
}

/// loads the full index from database into memory
fn load_index() {
    INDEX.with(|idx| {
        let mut index = idx.borrow_mut();

        // load corpus stats
        Spi::connect(|client| {
            let sql = "SELECT total_docs, avg_title_len, avg_content_len FROM search_corpus_stats WHERE id = 1";
            let result = client.select(sql, None, &[]);
            if let Ok(table) = result {
                for row in table {
                    let total: Option<i64> = row.get_by_name("total_docs").ok().flatten();
                    let avg_title: Option<f64> = row.get_by_name("avg_title_len").ok().flatten();
                    let avg_content: Option<f64> = row.get_by_name("avg_content_len").ok().flatten();
                    index.stats = CorpusStats {
                        total_docs: total.unwrap_or(0),
                        avg_title_len: avg_title.unwrap_or(0.0),
                        avg_content_len: avg_content.unwrap_or(0.0),
                    };
                }
            }
        });

        // load all terms with their postings
        index.terms.clear();
        Spi::connect(|client| {
            let sql = r#"
                SELECT t.term, t.doc_freq, sp.page_id, sp.title_tf, sp.content_tf
                FROM search_terms t
                JOIN search_postings sp ON sp.term_id = t.id
                ORDER BY t.term, sp.page_id
            "#;
            let result = client.select(sql, None, &[]);
            if let Ok(table) = result {
                for row in table {
                    let term: Option<String> = row.get_by_name("term").ok().flatten();
                    let doc_freq: Option<i64> = row.get_by_name("doc_freq").ok().flatten();
                    let page_id: Option<i64> = row.get_by_name("page_id").ok().flatten();
                    let title_tf: Option<i16> = row.get_by_name("title_tf").ok().flatten();
                    let content_tf: Option<i16> = row.get_by_name("content_tf").ok().flatten();

                    if let (Some(term), Some(pid)) = (term, page_id) {
                        let posting = Posting {
                            page_id: pid,
                            title_tf: title_tf.unwrap_or(0),
                            content_tf: content_tf.unwrap_or(0),
                        };

                        index
                            .terms
                            .entry(term)
                            .and_modify(|e| e.postings.push(posting.clone()))
                            .or_insert_with(|| TermEntry {
                                doc_freq: doc_freq.unwrap_or(1),
                                postings: vec![posting],
                            });
                    }
                }
            }
        });

        // load all document metadata
        index.docs.clear();
        Spi::connect(|client| {
            let sql = r#"
                SELECT 
                    p.id,
                    COALESCE(p.url, '') AS url,
                    COALESCE(p.title, '') AS title,
                    COALESCE(p.excerpt, LEFT(p.content, 200), '') AS excerpt,
                    COALESCE(sd.title_len, 0) AS title_len,
                    COALESCE(sd.content_len, 0) AS content_len,
                    COALESCE(p.pagerank, 0)::float8 AS pagerank
                FROM pages p
                LEFT JOIN search_doc_stats sd ON sd.page_id = p.id
            "#;
            let result = client.select(sql, None, &[]);
            if let Ok(table) = result {
                for row in table {
                    let id: Option<i64> = row.get_by_name("id").ok().flatten();
                    let url: Option<String> = row.get_by_name("url").ok().flatten();
                    let title: Option<String> = row.get_by_name("title").ok().flatten();
                    let excerpt: Option<String> = row.get_by_name("excerpt").ok().flatten();
                    let title_len: Option<i32> = row.get_by_name("title_len").ok().flatten();
                    let content_len: Option<i32> = row.get_by_name("content_len").ok().flatten();
                    let pagerank: Option<f64> = row.get_by_name("pagerank").ok().flatten();

                    if let Some(id) = id {
                        index.docs.insert(
                            id,
                            DocMeta {
                                url: url.unwrap_or_default(),
                                title: title.unwrap_or_default(),
                                excerpt: excerpt.unwrap_or_default(),
                                title_len: title_len.unwrap_or(0),
                                content_len: content_len.unwrap_or(0),
                                pagerank: pagerank.unwrap_or(0.0),
                            },
                        );
                    }
                }
            }
        });

        index.loaded = true;
    });
}

/// ensures index is loaded
fn ensure_loaded() {
    INDEX.with(|idx| {
        if !idx.borrow().loaded {
            drop(idx.borrow());
            load_index();
        }
    });
}

/// pure in memory search with no spi at query time
fn search_mem_internal(query: &str, limit: usize) -> Vec<(i64, String, String, String, f64)> {
    ensure_loaded();
    search_mem_internal_no_load(query, limit)
}

/// search assuming index is already loaded (for accurate timing)
fn search_mem_internal_no_load(query: &str, limit: usize) -> Vec<(i64, String, String, String, f64)> {
    let stemmed_terms = tokenizer::tokenize_and_stem(query);
    if stemmed_terms.is_empty() {
        return Vec::new();
    }

    INDEX.with(|idx| {
        let index = idx.borrow();

        if index.stats.total_docs == 0 {
            return Vec::new();
        }

        // collect all matching docs with their term hits
        let mut doc_scores: HashMap<i64, (f64, usize)> = HashMap::new();
        let total_terms = stemmed_terms.len();

        for term in &stemmed_terms {
            if let Some(entry) = index.terms.get(term) {
                for posting in &entry.postings {
                    if let Some(doc) = index.docs.get(&posting.page_id) {
                        let mut term_score = 0.0;

                        if posting.title_tf > 0 {
                            let s = bm25::score_term(
                                posting.title_tf as f64,
                                doc.title_len,
                                index.stats.avg_title_len,
                                index.stats.total_docs,
                                entry.doc_freq,
                            );
                            term_score += bm25::TITLE_BOOST * s;
                        }

                        if posting.content_tf > 0 {
                            let s = bm25::score_term(
                                posting.content_tf as f64,
                                doc.content_len,
                                index.stats.avg_content_len,
                                index.stats.total_docs,
                                entry.doc_freq,
                            );
                            term_score += bm25::CONTENT_BOOST * s;
                        }

                        doc_scores
                            .entry(posting.page_id)
                            .and_modify(|(score, count)| {
                                *score += term_score;
                                *count += 1;
                            })
                            .or_insert((term_score, 1));
                    }
                }
            }
        }

        // apply coverage boost and pagerank
        let mut results: Vec<(i64, f64)> = doc_scores
            .iter()
            .filter_map(|(&page_id, &(bm25_score, terms_matched))| {
                index.docs.get(&page_id).map(|doc| {
                    let boosted = bm25::apply_coverage_boost(bm25_score, terms_matched, total_terms);
                    let pr = bm25::pagerank_score(doc.pagerank);
                    (page_id, boosted + pr)
                })
            })
            .filter(|(_, score)| *score > 0.0)
            .collect();

        results.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        results.truncate(limit);

        // build final output
        results
            .into_iter()
            .filter_map(|(page_id, score)| {
                index.docs.get(&page_id).map(|doc| {
                    (
                        page_id,
                        doc.url.clone(),
                        doc.title.clone(),
                        doc.excerpt.clone(),
                        score,
                    )
                })
            })
            .collect()
    })
}

/// blazing fast in-memory search
#[pg_extern]
pub fn search_mem(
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
    let results = search_mem_internal(query, limit);
    TableIterator::new(results)
}

/// in-memory search with timing (excludes load time if already loaded)
#[pg_extern]
pub fn search_mem_timed(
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
        pgrx::name!(was_cached, bool),
    ),
> {
    let was_cached = INDEX.with(|idx| idx.borrow().loaded);

    // ensure loaded before timing
    ensure_loaded();

    let start = std::time::Instant::now();
    let limit = if result_limit <= 0 { 10 } else { result_limit } as usize;
    let results = search_mem_internal_no_load(query, limit);
    let elapsed = start.elapsed().as_micros() as i64;

    let timed: Vec<_> = results
        .into_iter()
        .map(|(pid, url, title, excerpt, score)| (pid, url, title, excerpt, score, elapsed, was_cached))
        .collect();

    TableIterator::new(timed)
}

/// reload the in-memory index from database
#[pg_extern]
pub fn search_mem_reload() -> TableIterator<
    'static,
    (
        pgrx::name!(terms_loaded, i64),
        pgrx::name!(docs_loaded, i64),
        pgrx::name!(load_time_ms, i64),
    ),
> {
    let start = std::time::Instant::now();

    INDEX.with(|idx| {
        idx.borrow_mut().loaded = false;
    });
    load_index();

    let (terms, docs) = INDEX.with(|idx| {
        let index = idx.borrow();
        (index.terms.len() as i64, index.docs.len() as i64)
    });

    let elapsed = start.elapsed().as_millis() as i64;

    TableIterator::new(vec![(terms, docs, elapsed)])
}

/// get memory index stats
#[pg_extern]
pub fn search_mem_stats() -> TableIterator<
    'static,
    (
        pgrx::name!(loaded, bool),
        pgrx::name!(terms_count, i64),
        pgrx::name!(docs_count, i64),
        pgrx::name!(total_postings, i64),
    ),
> {
    ensure_loaded();

    let stats = INDEX.with(|idx| {
        let index = idx.borrow();
        let total_postings: i64 = index.terms.values().map(|e| e.postings.len() as i64).sum();
        (
            index.loaded,
            index.terms.len() as i64,
            index.docs.len() as i64,
            total_postings,
        )
    });

    TableIterator::new(vec![stats])
}


