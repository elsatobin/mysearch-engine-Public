/// pagerank algorithm implementation
///
/// computes pagerank scores based on the link graph stored in the database.
/// uses power iteration with configurable damping factor and convergence threshold.

use pgrx::prelude::*;
use std::collections::HashMap;

/// damping factor (probability of following a link vs random jump)
pub const DAMPING_FACTOR: f64 = 0.85;

/// convergence threshold for stopping iteration
pub const CONVERGENCE_THRESHOLD: f64 = 1e-6;

/// maximum number of iterations
pub const MAX_ITERATIONS: i32 = 100;

/// link structure for pagerank computation
struct LinkGraph {
    page_ids: Vec<i64>,
    _id_to_index: HashMap<i64, usize>,
    outgoing_links: Vec<Vec<usize>>,
    incoming_links: Vec<Vec<usize>>,
}

impl LinkGraph {
    fn from_database() -> Self {
        let mut page_ids: Vec<i64> = Vec::new();
        let mut id_to_index: HashMap<i64, usize> = HashMap::new();

        Spi::connect(|client| {
            let result = client.select("SELECT id FROM pages", None, &[]);
            if let Ok(table) = result {
                for row in table {
                    let id: Option<i64> = row.get_by_name("id").ok().flatten();
                    if let Some(id) = id {
                        id_to_index.insert(id, page_ids.len());
                        page_ids.push(id);
                    }
                }
            }
        });

        let n = page_ids.len();
        let mut outgoing_links: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut incoming_links: Vec<Vec<usize>> = vec![Vec::new(); n];

        Spi::connect(|client| {
            let sql = "SELECT from_page_id, to_page_id FROM links WHERE to_page_id IS NOT NULL";
            let result = client.select(sql, None, &[]);
            if let Ok(table) = result {
                for row in table {
                    let from_id: Option<i64> = row.get_by_name("from_page_id").ok().flatten();
                    let to_id: Option<i64> = row.get_by_name("to_page_id").ok().flatten();

                    if let (Some(from_id), Some(to_id)) = (from_id, to_id) {
                        if let (Some(&from_idx), Some(&to_idx)) =
                            (id_to_index.get(&from_id), id_to_index.get(&to_id))
                        {
                            outgoing_links[from_idx].push(to_idx);
                            incoming_links[to_idx].push(from_idx);
                        }
                    }
                }
            }
        });

        LinkGraph {
            page_ids,
            _id_to_index: id_to_index,
            outgoing_links,
            incoming_links,
        }
    }

    fn num_pages(&self) -> usize {
        self.page_ids.len()
    }

    fn outgoing_count(&self, idx: usize) -> usize {
        self.outgoing_links[idx].len()
    }
}

/// computes pagerank scores using power iteration
fn compute_pagerank_scores(
    graph: &LinkGraph,
    damping: f64,
    threshold: f64,
    max_iter: i32,
) -> (Vec<f64>, i32) {
    let n = graph.num_pages();
    if n == 0 {
        return (Vec::new(), 0);
    }

    let initial_score = 1.0 / n as f64;
    let mut scores: Vec<f64> = vec![initial_score; n];
    let mut new_scores: Vec<f64> = vec![0.0; n];

    let random_jump = (1.0 - damping) / n as f64;

    let mut iterations = 0;
    for _ in 0..max_iter {
        iterations += 1;

        let mut dangling_sum = 0.0;
        for i in 0..n {
            if graph.outgoing_count(i) == 0 {
                dangling_sum += scores[i];
            }
        }
        let dangling_contribution = damping * dangling_sum / n as f64;

        for i in 0..n {
            let mut link_sum = 0.0;
            for &from_idx in &graph.incoming_links[i] {
                let out_count = graph.outgoing_count(from_idx);
                if out_count > 0 {
                    link_sum += scores[from_idx] / out_count as f64;
                }
            }
            new_scores[i] = random_jump + damping * link_sum + dangling_contribution;
        }

        let mut diff = 0.0;
        for i in 0..n {
            diff += (new_scores[i] - scores[i]).abs();
        }

        std::mem::swap(&mut scores, &mut new_scores);

        if diff < threshold {
            break;
        }
    }

    (scores, iterations)
}

/// saves pagerank scores to the database
fn save_scores(graph: &LinkGraph, scores: &[f64]) -> i64 {
    let mut updated: i64 = 0;

    for (idx, &score) in scores.iter().enumerate() {
        let page_id = graph.page_ids[idx];
        let sql = format!(
            "UPDATE pages SET pagerank = {} WHERE id = {}",
            score, page_id
        );
        let result = Spi::run(&sql);
        if result.is_ok() {
            updated += 1;
        }
    }

    updated
}

/// compute and store pagerank scores for all pages
#[pg_extern]
pub fn compute_pagerank() -> TableIterator<
    'static,
    (
        pgrx::name!(pages_processed, i64),
        pgrx::name!(iterations, i32),
        pgrx::name!(damping_factor, f64),
    ),
> {
    compute_pagerank_with_params(DAMPING_FACTOR, CONVERGENCE_THRESHOLD, MAX_ITERATIONS)
}

/// compute pagerank with custom parameters
#[pg_extern]
pub fn compute_pagerank_with_params(
    damping: f64,
    threshold: f64,
    max_iter: i32,
) -> TableIterator<
    'static,
    (
        pgrx::name!(pages_processed, i64),
        pgrx::name!(iterations, i32),
        pgrx::name!(damping_factor, f64),
    ),
> {
    let graph = LinkGraph::from_database();
    let (scores, iterations) = compute_pagerank_scores(&graph, damping, threshold, max_iter);
    let pages_processed = save_scores(&graph, &scores);

    TableIterator::new(vec![(pages_processed, iterations, damping)])
}

/// get pagerank statistics
#[pg_extern]
pub fn pagerank_stats() -> TableIterator<
    'static,
    (
        pgrx::name!(total_pages, i64),
        pgrx::name!(pages_with_links, i64),
        pgrx::name!(total_links, i64),
        pgrx::name!(avg_outgoing_links, f64),
        pgrx::name!(max_pagerank, f64),
        pgrx::name!(min_pagerank, f64),
        pgrx::name!(avg_pagerank, f64),
    ),
> {
    let stats = Spi::connect(|client| {
        let sql = r#"
            SELECT
                (SELECT COUNT(*) FROM pages)::bigint AS total_pages,
                (SELECT COUNT(DISTINCT from_page_id) FROM links)::bigint AS pages_with_links,
                (SELECT COUNT(*) FROM links WHERE to_page_id IS NOT NULL)::bigint AS total_links,
                COALESCE((
                    SELECT AVG(cnt)::float8
                    FROM (SELECT from_page_id, COUNT(*) AS cnt FROM links GROUP BY from_page_id) sub
                ), 0) AS avg_outgoing,
                COALESCE((SELECT MAX(pagerank) FROM pages), 0)::float8 AS max_pr,
                COALESCE((SELECT MIN(pagerank) FROM pages WHERE pagerank > 0), 0)::float8 AS min_pr,
                COALESCE((SELECT AVG(pagerank) FROM pages WHERE pagerank > 0), 0)::float8 AS avg_pr
        "#;

        let result = client.select(sql, None, &[]);
        if let Ok(table) = result {
            for row in table {
                let total_pages: Option<i64> = row.get_by_name("total_pages").ok().flatten();
                let pages_with_links: Option<i64> =
                    row.get_by_name("pages_with_links").ok().flatten();
                let total_links: Option<i64> = row.get_by_name("total_links").ok().flatten();
                let avg_outgoing: Option<f64> = row.get_by_name("avg_outgoing").ok().flatten();
                let max_pr: Option<f64> = row.get_by_name("max_pr").ok().flatten();
                let min_pr: Option<f64> = row.get_by_name("min_pr").ok().flatten();
                let avg_pr: Option<f64> = row.get_by_name("avg_pr").ok().flatten();

                return (
                    total_pages.unwrap_or(0),
                    pages_with_links.unwrap_or(0),
                    total_links.unwrap_or(0),
                    avg_outgoing.unwrap_or(0.0),
                    max_pr.unwrap_or(0.0),
                    min_pr.unwrap_or(0.0),
                    avg_pr.unwrap_or(0.0),
                );
            }
        }
        (0i64, 0i64, 0i64, 0.0f64, 0.0f64, 0.0f64, 0.0f64)
    });

    TableIterator::new(vec![stats])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_damping_factor_valid() {
        assert!(DAMPING_FACTOR > 0.0 && DAMPING_FACTOR < 1.0);
    }

    #[test]
    fn test_convergence_threshold_positive() {
        assert!(CONVERGENCE_THRESHOLD > 0.0);
    }
}

