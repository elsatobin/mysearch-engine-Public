/// process-local cache for search data
///
/// caches corpus stats within the backend process to avoid repeated sql queries
/// still very effective since postgres backends are long-lived

use pgrx::prelude::*;
use std::cell::RefCell;

/// cached corpus statistics
struct CachedCorpusStats {
    total_docs: i64,
    avg_title_len: f64,
    avg_content_len: f64,
    initialized: bool,
}

impl Default for CachedCorpusStats {
    fn default() -> Self {
        Self {
            total_docs: 0,
            avg_title_len: 0.0,
            avg_content_len: 0.0,
            initialized: false,
        }
    }
}

thread_local! {
    static CORPUS_STATS_CACHE: RefCell<CachedCorpusStats> = RefCell::new(CachedCorpusStats::default());
}

/// loads stats from database
fn load_stats_from_db() -> Option<(i64, f64, f64)> {
    Spi::connect(|client| {
        let sql =
            "SELECT total_docs, avg_title_len, avg_content_len FROM search_corpus_stats WHERE id = 1";
        let result = client.select(sql, None, &[]);

        if let Ok(table) = result {
            for row in table {
                let total: Option<i64> = row.get_by_name("total_docs").ok().flatten();
                let avg_title: Option<f64> = row.get_by_name("avg_title_len").ok().flatten();
                let avg_content: Option<f64> = row.get_by_name("avg_content_len").ok().flatten();

                return Some((
                    total.unwrap_or(0),
                    avg_title.unwrap_or(0.0),
                    avg_content.unwrap_or(0.0),
                ));
            }
        }
        None
    })
}

/// gets corpus stats from cache, loading from db if needed
pub fn get_cached_stats() -> (i64, f64, f64) {
    CORPUS_STATS_CACHE.with(|cache| {
        let mut c = cache.borrow_mut();

        if !c.initialized {
            if let Some((total, avg_title, avg_content)) = load_stats_from_db() {
                c.total_docs = total;
                c.avg_title_len = avg_title;
                c.avg_content_len = avg_content;
                c.initialized = true;
            }
        }

        (c.total_docs, c.avg_title_len, c.avg_content_len)
    })
}

/// refreshes the cache from database
pub fn refresh_cache() {
    CORPUS_STATS_CACHE.with(|cache| {
        let mut c = cache.borrow_mut();

        if let Some((total, avg_title, avg_content)) = load_stats_from_db() {
            c.total_docs = total;
            c.avg_title_len = avg_title;
            c.avg_content_len = avg_content;
            c.initialized = true;
        }
    });
}

/// invalidates the cache, forcing reload on next access
#[allow(dead_code)]
pub fn invalidate_cache() {
    CORPUS_STATS_CACHE.with(|cache| {
        cache.borrow_mut().initialized = false;
    });
}

/// manually refresh the search cache
#[pg_extern]
pub fn search_refresh_cache() -> bool {
    refresh_cache();
    true
}

/// check cache status
#[pg_extern]
pub fn search_cache_status() -> TableIterator<
    'static,
    (
        pgrx::name!(initialized, bool),
        pgrx::name!(total_docs, i64),
        pgrx::name!(avg_title_len, f64),
        pgrx::name!(avg_content_len, f64),
    ),
> {
    let (initialized, total, avg_title, avg_content) = CORPUS_STATS_CACHE.with(|cache| {
        let c = cache.borrow();
        (c.initialized, c.total_docs, c.avg_title_len, c.avg_content_len)
    });

    TableIterator::new(vec![(initialized, total, avg_title, avg_content)])
}

