-- add pagerank score to pages for link-based ranking

ALTER TABLE pages ADD COLUMN pagerank DOUBLE PRECISION DEFAULT 0.0;

CREATE INDEX pages_pagerank_idx ON pages(pagerank DESC);

-- unique constraint on links to prevent duplicates
ALTER TABLE links ADD CONSTRAINT links_from_to_url_unique UNIQUE (from_page_id, to_url);

