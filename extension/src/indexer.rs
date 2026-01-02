/// inverted index builder and maintenance
///
/// builds precomputed term frequency data for fast bm25 scoring
/// avoids runtime text scanning by storing all tf/df values upfront

use pgrx::prelude::*;
use std::collections::HashMap;

use crate::bm25;
use crate::cache;
use crate::tokenizer;

const BATCH_INSERT_SIZE: usize = 50000;

struct PageTermData {
    page_id: i64,
    title_len: usize,
    content_len: usize,
    word_count: i32,
    /// term -> (title_tf, content_tf)
    terms: HashMap<String, (i32, i32)>,
}

/// fetches and processes all pages, returning term data for each
fn process_pages(page_ids: &[i64]) -> Vec<PageTermData> {
    let mut results = Vec::with_capacity(page_ids.len());

    if page_ids.is_empty() {
        return results;
    }

    let ids_str = page_ids
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");

    let pages: Vec<(i64, String, String)> = Spi::connect(|client| {
        let sql = format!(
            r#"
            SELECT id, COALESCE(title, '') AS title, COALESCE(content, '') AS content
            FROM pages 
            WHERE id IN ({})
            "#,
            ids_str
        );

        let mut data = Vec::new();
        let result = client.select(&sql, None, &[]);
        if let Ok(table) = result {
            for row in table {
                let id: Option<i64> = row.get_by_name("id").ok().flatten(); 
                let title: Option<String> = row.get_by_name("title").ok().flatten();
                let content: Option<String> = row.get_by_name("content").ok().flatten();
                if let Some(id) = id {
                    data.push((id, title.unwrap_or_default(), content.unwrap_or_default()));
                }
            }
        }
        data
    });

    for (page_id, title, content) in pages {
        let title_lower = title.to_lowercase();
        let content_lower = content.to_lowercase();

        let title_terms = extract_term_frequencies(&title_lower);
        let content_terms = extract_term_frequencies(&content_lower);

        let mut all_terms: HashMap<String, (i32, i32)> = HashMap::new();
        for (term, tf) in title_terms {
            all_terms.entry(term).or_insert((0, 0)).0 = tf;
        }
        for (term, tf) in content_terms {
            all_terms.entry(term).or_insert((0, 0)).1 = tf;
        }

        let word_count = count_words(&content_lower);

        results.push(PageTermData {
            page_id,
            title_len: title.len(),
            content_len: content.len(),
            word_count,
            terms: all_terms,
        });
    }

    results
}

/// bulk inserts doc stats, assumes clean table with no conflicts
fn bulk_insert_doc_stats(pages: &[PageTermData]) {
    if pages.is_empty() {
        return;
    }

    for chunk in pages.chunks(BATCH_INSERT_SIZE) {
        let values: Vec<String> = chunk
            .iter()
            .map(|p| format!("({}, {}, {}, {})", p.page_id, p.title_len, p.content_len, p.word_count))
            .collect();

        let sql = format!(
            "INSERT INTO search_doc_stats (page_id, title_len, content_len, word_count) VALUES {}",
            values.join(", ")
        );

        let _ = Spi::run(&sql);
    }
}

/// collects all unique terms and their document frequencies, then bulk inserts
/// returns mapping of term -> term_id
fn bulk_insert_terms(pages: &[PageTermData]) -> HashMap<String, i32> {
    let mut term_to_id: HashMap<String, i32> = HashMap::new();

    if pages.is_empty() {
        return term_to_id;
    }

    // count document frequency for each term
    let mut term_doc_freq: HashMap<String, i32> = HashMap::new();
    for page in pages {
        for term in page.terms.keys() {
            *term_doc_freq.entry(term.clone()).or_insert(0) += 1;
        }
    }

    // bulk insert all terms at once using a large VALUES clause
    let mut values: Vec<String> = Vec::with_capacity(term_doc_freq.len());
    for (term, df) in &term_doc_freq {
        let escaped = term.replace('\'', "''");
        values.push(format!("('{}', {})", escaped, df));
    }

    // insert in chunks, assumes clean table
    for chunk in values.chunks(BATCH_INSERT_SIZE) {
        let sql = format!(
            "INSERT INTO search_terms (term, doc_freq) VALUES {}",
            chunk.join(", ")
        );
        let _ = Spi::run(&sql);
    }

    // fetch all term ids in one query
    Spi::connect(|client| {
        let result = client.select("SELECT id, term FROM search_terms", None, &[]);
        if let Ok(table) = result {
            for row in table {
                let id: Option<i32> = row.get_by_name("id").ok().flatten();
                let term: Option<String> = row.get_by_name("term").ok().flatten();
                if let (Some(id), Some(term)) = (id, term) {
                    term_to_id.insert(term, id);
                }
            }
        }
    });

    term_to_id
}

/// bulk inserts postings using batched VALUES clauses
fn bulk_insert_postings(pages: &[PageTermData], term_to_id: &HashMap<String, i32>) -> i64 {
    let mut total: i64 = 0;
    let mut values: Vec<String> = Vec::with_capacity(BATCH_INSERT_SIZE);

    for page in pages {
        for (term, (title_tf, content_tf)) in &page.terms {
            if let Some(&term_id) = term_to_id.get(term) {
                values.push(format!("({},{},{},{})", term_id, page.page_id, title_tf, content_tf));
                total += 1;

                if values.len() >= BATCH_INSERT_SIZE {
                    flush_postings(&values);
                    values.clear();
                }
            }
        }
    }

    if !values.is_empty() {
        flush_postings(&values);
    }

    total
}

fn flush_postings(values: &[String]) {
    if values.is_empty() {
        return;
    }

    let sql = format!(
        "INSERT INTO search_postings (term_id, page_id, title_tf, content_tf) VALUES {}",
        values.join(",")
    );

    let _ = Spi::run(&sql);
}

/// bulk inserts terms and postings
fn bulk_insert_terms_and_postings(pages: &[PageTermData]) -> (i64, i64) {
    let term_to_id = bulk_insert_terms(pages);
    let postings = bulk_insert_postings(pages, &term_to_id);
    (term_to_id.len() as i64, postings)
}

/// indexes a batch of pages using bulk operations
fn index_batch(page_ids: &[i64]) -> (i64, i64) {
    let pages = process_pages(page_ids);
    bulk_insert_doc_stats(&pages);
    bulk_insert_terms_and_postings(&pages)
}

/// indexes a single page, extracting terms and storing frequencies
fn index_single_page(page_id: i64) -> (i64, i64) {
    index_batch(&[page_id])
}

/// extracts term frequencies from text
fn extract_term_frequencies(text: &str) -> HashMap<String, i32> {
    let mut freq: HashMap<String, i32> = HashMap::new();

    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if word.len() < bm25::MIN_TERM_LENGTH {
            continue;
        }
        if tokenizer::is_stop_word(word) {
            continue;
        }

        let stemmed = tokenizer::stem_word(word);
        *freq.entry(stemmed).or_insert(0) += 1;
    }

    freq
}

/// counts words in text (for statistics)
fn count_words(text: &str) -> i32 {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2)
        .count() as i32
}

/// updates corpus-level statistics and refreshes cache
fn update_corpus_stats() {
    let _ = Spi::run(
        r#"
        UPDATE search_corpus_stats SET
            total_docs = (SELECT COUNT(*) FROM search_doc_stats),
            avg_title_len = COALESCE((SELECT AVG(title_len) FROM search_doc_stats), 0),
            avg_content_len = COALESCE((SELECT AVG(content_len) FROM search_doc_stats), 0),
            avg_word_count = COALESCE((SELECT AVG(word_count) FROM search_doc_stats), 0),
            last_updated = NOW()
        WHERE id = 1
        "#,
    );

    let _ = Spi::run(
        r#"
        UPDATE search_index_meta SET
            value = (SELECT COUNT(*)::text::jsonb FROM search_doc_stats),
            updated_at = NOW()
        WHERE key = 'indexed_pages'
        "#,
    );

    cache::refresh_cache();
}

/// builds the full inverted index from scratch
#[pg_extern]
pub fn search_build_index() -> TableIterator<
    'static,
    (
        pgrx::name!(pages_indexed, i64),
        pgrx::name!(terms_created, i64),
        pgrx::name!(postings_created, i64),
        pgrx::name!(duration_ms, i64),
    ),
> {
    search_build_index_with_batch(1000)
}

/// builds index with configurable batch size
#[pg_extern]
pub fn search_build_index_with_batch(
    batch_size: i32,
) -> TableIterator<
    'static,
    (
        pgrx::name!(pages_indexed, i64),
        pgrx::name!(terms_created, i64),
        pgrx::name!(postings_created, i64),
        pgrx::name!(duration_ms, i64),
    ),
> {
    let start = std::time::Instant::now();

    // drop indexes and constraints for faster bulk loading
    let _ = Spi::run("DROP INDEX IF EXISTS search_terms_term_idx");
    let _ = Spi::run("DROP INDEX IF EXISTS search_postings_page_idx");
    let _ = Spi::run("ALTER TABLE search_postings DROP CONSTRAINT IF EXISTS search_postings_pkey");

    let _ = Spi::run("TRUNCATE search_postings, search_terms, search_doc_stats CASCADE");

    let page_ids: Vec<i64> = Spi::connect(|client| {
        let mut ids = Vec::new();
        let result = client.select(
            "SELECT id FROM pages WHERE title IS NOT NULL OR content IS NOT NULL ORDER BY id",
            None,
            &[],
        );

        if let Ok(table) = result {
            for row in table {
                let id: Option<i64> = row.get_by_name("id").ok().flatten();
                if let Some(id) = id {
                    ids.push(id);
                }
            }
        }
        ids
    });

    let batch = if batch_size <= 0 { 1000 } else { batch_size as usize };

    let mut total_terms: i64 = 0;
    let mut total_postings: i64 = 0;

    for chunk in page_ids.chunks(batch) {
        let (terms, postings) = index_batch(chunk);
        total_terms += terms;
        total_postings += postings;
    }

    // recreate indexes and constraints after bulk load
    let _ = Spi::run("ALTER TABLE search_postings ADD PRIMARY KEY (term_id, page_id)");
    let _ = Spi::run("CREATE INDEX IF NOT EXISTS search_terms_term_idx ON search_terms(term)");
    let _ = Spi::run("CREATE INDEX IF NOT EXISTS search_postings_page_idx ON search_postings(page_id)");

    update_corpus_stats();

    let duration_ms = start.elapsed().as_millis() as i64;

    TableIterator::new(vec![(
        page_ids.len() as i64,
        total_terms,
        total_postings,
        duration_ms,
    )])
}

/// indexes new pages that are not yet in the inverted index
#[pg_extern]
pub fn search_index_new_pages() -> TableIterator<
    'static,
    (
        pgrx::name!(pages_indexed, i64),
        pgrx::name!(duration_ms, i64),
    ),
> {
    let start = std::time::Instant::now();

    let page_ids: Vec<i64> = Spi::connect(|client| {
        let mut ids = Vec::new();
        let sql = r#"
            SELECT p.id FROM pages p
            LEFT JOIN search_doc_stats s ON p.id = s.page_id
            WHERE s.page_id IS NULL
            AND (p.title IS NOT NULL OR p.content IS NOT NULL)
            ORDER BY p.id
        "#;

        let result = client.select(sql, None, &[]);
        if let Ok(table) = result {
            for row in table {
                let id: Option<i64> = row.get_by_name("id").ok().flatten();
                if let Some(id) = id {
                    ids.push(id);
                }
            }
        }
        ids
    });

    for &page_id in &page_ids {
        let _ = index_single_page(page_id);
    }

    if !page_ids.is_empty() {
        update_corpus_stats();
    }

    let duration_ms = start.elapsed().as_millis() as i64;

    TableIterator::new(vec![(page_ids.len() as i64, duration_ms)])
}

/// reindexes a specific page (after update)
#[pg_extern]
pub fn search_reindex_page(page_id: i64) -> bool {
    let _ = Spi::run(&format!(
        r#"
        DELETE FROM search_postings WHERE page_id = {};
        UPDATE search_terms SET doc_freq = doc_freq - 1 
        WHERE id IN (SELECT term_id FROM search_postings WHERE page_id = {});
        DELETE FROM search_doc_stats WHERE page_id = {};
        "#,
        page_id, page_id, page_id
    ));

    let (_, postings) = index_single_page(page_id);
    update_corpus_stats();

    postings > 0
}

/// cleans up orphaned index entries (deleted pages)
#[pg_extern]
pub fn search_vacuum() -> TableIterator<
    'static,
    (
        pgrx::name!(orphaned_postings_removed, i64),
        pgrx::name!(orphaned_doc_stats_removed, i64),
        pgrx::name!(zero_df_terms_removed, i64),
        pgrx::name!(duration_ms, i64),
    ),
> {
    let start = std::time::Instant::now();

    let orphaned_postings: i64 = Spi::connect(|client| {
        let sql = r#"
            WITH deleted AS (
                DELETE FROM search_postings sp
                WHERE NOT EXISTS (SELECT 1 FROM pages p WHERE p.id = sp.page_id)
                RETURNING 1
            )
            SELECT COUNT(*)::bigint FROM deleted
        "#;

        let result = client.select(sql, None, &[]);
        if let Ok(table) = result {
            for row in table {
                let count: Option<i64> = row.get_by_name("count").ok().flatten();
                return count.unwrap_or(0);
            }
        }
        0
    });

    let orphaned_doc_stats: i64 = Spi::connect(|client| {
        let sql = r#"
            WITH deleted AS (
                DELETE FROM search_doc_stats s
                WHERE NOT EXISTS (SELECT 1 FROM pages p WHERE p.id = s.page_id)
                RETURNING 1
            )
            SELECT COUNT(*)::bigint FROM deleted
        "#;

        let result = client.select(sql, None, &[]);
        if let Ok(table) = result {
            for row in table {
                let count: Option<i64> = row.get_by_name("count").ok().flatten();
                return count.unwrap_or(0);
            }
        }
        0
    });

    let zero_df_terms: i64 = Spi::connect(|client| {
        let sql = r#"
            WITH deleted AS (
                DELETE FROM search_terms t
                WHERE NOT EXISTS (SELECT 1 FROM search_postings sp WHERE sp.term_id = t.id)
                RETURNING 1
            )
            SELECT COUNT(*)::bigint FROM deleted
        "#;

        let result = client.select(sql, None, &[]);
        if let Ok(table) = result {
            for row in table {
                let count: Option<i64> = row.get_by_name("count").ok().flatten();
                return count.unwrap_or(0);
            }
        }
        0
    });

    if orphaned_postings > 0 || orphaned_doc_stats > 0 {
        update_corpus_stats();
    }

    let duration_ms = start.elapsed().as_millis() as i64;

    TableIterator::new(vec![(
        orphaned_postings,
        orphaned_doc_stats,
        zero_df_terms,
        duration_ms,
    )])
}

/// recalculates document frequencies for all terms
#[pg_extern]
pub fn search_recalc_doc_freqs() -> TableIterator<
    'static,
    (
        pgrx::name!(terms_updated, i64),
        pgrx::name!(duration_ms, i64),
    ),
> {
    let start = std::time::Instant::now();

    let terms_updated: i64 = Spi::connect(|client| {
        let sql = r#"
            WITH new_counts AS (
                SELECT term_id, COUNT(DISTINCT page_id) AS cnt
                FROM search_postings
                GROUP BY term_id
            )
            UPDATE search_terms t
            SET doc_freq = nc.cnt
            FROM new_counts nc
            WHERE t.id = nc.term_id
            AND t.doc_freq != nc.cnt
        "#;

        let result = client.select(sql, None, &[]);
        if let Ok(table) = result {
            for row in table {
                let count: Option<i64> = row.get_by_name("count").ok().flatten();
                return count.unwrap_or(0);
            }
        }
        0
    });

    update_corpus_stats();

    let duration_ms = start.elapsed().as_millis() as i64;

    TableIterator::new(vec![(terms_updated, duration_ms)])
}

/// returns index statistics
#[pg_extern]
pub fn search_index_stats() -> TableIterator<
    'static,
    (
        pgrx::name!(total_terms, i64),
        pgrx::name!(total_postings, i64),
        pgrx::name!(indexed_pages, i64),
        pgrx::name!(avg_terms_per_page, f64),
        pgrx::name!(index_size_mb, f64),
    ),
> {
    let stats = Spi::connect(|client| {
        let sql = r#"
            SELECT
                (SELECT COUNT(*) FROM search_terms)::bigint AS total_terms,
                (SELECT COUNT(*) FROM search_postings)::bigint AS total_postings,
                (SELECT COUNT(*) FROM search_doc_stats)::bigint AS indexed_pages,
                COALESCE(
                    (SELECT COUNT(*)::float8 FROM search_postings) / 
                    NULLIF((SELECT COUNT(*) FROM search_doc_stats), 0),
                    0
                ) AS avg_terms_per_page,
                COALESCE(
                    (pg_relation_size('search_terms') + 
                     pg_relation_size('search_postings') + 
                     pg_relation_size('search_doc_stats')) / 1024.0 / 1024.0,
                    0
                )::float8 AS index_size_mb
        "#;

        let result = client.select(sql, None, &[]);
        if let Ok(table) = result {
            for row in table {
                let total_terms: Option<i64> = row.get_by_name("total_terms").ok().flatten();
                let total_postings: Option<i64> = row.get_by_name("total_postings").ok().flatten();
                let indexed_pages: Option<i64> = row.get_by_name("indexed_pages").ok().flatten();
                let avg_terms: Option<f64> = row.get_by_name("avg_terms_per_page").ok().flatten();
                let size_mb: Option<f64> = row.get_by_name("index_size_mb").ok().flatten();

                return (
                    total_terms.unwrap_or(0),
                    total_postings.unwrap_or(0),
                    indexed_pages.unwrap_or(0),
                    avg_terms.unwrap_or(0.0),
                    size_mb.unwrap_or(0.0),
                );
            }
        }
        (0i64, 0i64, 0i64, 0.0f64, 0.0f64)
    });

    TableIterator::new(vec![stats])
}


