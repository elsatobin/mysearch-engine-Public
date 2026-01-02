-- inverted index for fast bm25 scoring
-- eliminates runtime text scanning by precomputing term frequencies

-- term dictionary: unique stemmed terms across all documents
CREATE TABLE search_terms (
    id SERIAL PRIMARY KEY,
    term TEXT NOT NULL UNIQUE,
    doc_freq BIGINT NOT NULL DEFAULT 0
);

CREATE INDEX search_terms_term_idx ON search_terms(term);

-- posting list: maps terms to documents with precomputed frequencies
CREATE TABLE search_postings (
    term_id INTEGER NOT NULL REFERENCES search_terms(id) ON DELETE CASCADE,
    page_id BIGINT NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    title_tf SMALLINT NOT NULL DEFAULT 0,
    content_tf SMALLINT NOT NULL DEFAULT 0,
    PRIMARY KEY (term_id, page_id)
);

CREATE INDEX search_postings_page_idx ON search_postings(page_id);

-- precomputed document statistics for bm25 length normalization
CREATE TABLE search_doc_stats (
    page_id BIGINT PRIMARY KEY REFERENCES pages(id) ON DELETE CASCADE,
    title_len INTEGER NOT NULL DEFAULT 0,
    content_len INTEGER NOT NULL DEFAULT 0,
    word_count INTEGER NOT NULL DEFAULT 0
);

-- corpus-level statistics (singleton row for fast access)
CREATE TABLE search_corpus_stats (
    id INTEGER PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    total_docs BIGINT NOT NULL DEFAULT 0,
    avg_title_len DOUBLE PRECISION NOT NULL DEFAULT 0,
    avg_content_len DOUBLE PRECISION NOT NULL DEFAULT 0,
    avg_word_count DOUBLE PRECISION NOT NULL DEFAULT 0,
    last_updated TIMESTAMPTZ DEFAULT NOW()
);

INSERT INTO search_corpus_stats (id) VALUES (1);

-- index metadata for tracking index health
CREATE TABLE search_index_meta (
    key TEXT PRIMARY KEY,
    value JSONB NOT NULL,
    updated_at TIMESTAMPTZ DEFAULT NOW()
);

INSERT INTO search_index_meta (key, value) VALUES
    ('version', '"1.0"'),
    ('indexed_pages', '0'),
    ('pending_pages', '0');


