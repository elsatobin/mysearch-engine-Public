-- search engine schema
-- supports both wikipedia and general web crawling

-- sources represent different crawl origins (wikipedia, custom domains, etc.)
CREATE TABLE sources (
    id SERIAL PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    base_url TEXT NOT NULL,
    source_type TEXT NOT NULL CHECK (source_type IN ('wikipedia', 'web')),
    config JSONB DEFAULT '{}',
    created_at TIMESTAMPTZ DEFAULT NOW(),
    updated_at TIMESTAMPTZ DEFAULT NOW()
);

-- domains track individual websites for web crawling
CREATE TABLE domains (
    id SERIAL PRIMARY KEY,
    source_id INTEGER REFERENCES sources(id) ON DELETE CASCADE,
    domain TEXT NOT NULL UNIQUE,
    robots_txt TEXT,
    crawl_delay_ms INTEGER DEFAULT 1000,
    last_robots_fetch TIMESTAMPTZ,
    allowed BOOLEAN DEFAULT TRUE,
    created_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE INDEX domains_source_idx ON domains(source_id);

-- pages are the core searchable documents
CREATE TABLE pages (
    id BIGSERIAL PRIMARY KEY,
    source_id INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    domain_id INTEGER REFERENCES domains(id) ON DELETE SET NULL,
    
    -- url info
    url TEXT NOT NULL UNIQUE,
    canonical_url TEXT,
    
    -- content
    title TEXT,
    content TEXT,
    excerpt TEXT,
    
    -- metadata
    language TEXT DEFAULT 'en',
    content_type TEXT DEFAULT 'text/html',
    content_length INTEGER,
    
    -- crawl tracking
    http_status INTEGER,
    last_crawled_at TIMESTAMPTZ,
    last_modified_at TIMESTAMPTZ,
    etag TEXT,
    crawl_depth INTEGER DEFAULT 0,
    
    -- search vectors (generated for full-text search)
    ts_title TSVECTOR GENERATED ALWAYS AS (to_tsvector('english', COALESCE(title, ''))) STORED,
    ts_content TSVECTOR GENERATED ALWAYS AS (to_tsvector('english', COALESCE(content, ''))) STORED,
    
    created_at TIMESTAMPTZ DEFAULT NOW(),
    updated_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE INDEX pages_source_idx ON pages(source_id);
CREATE INDEX pages_domain_idx ON pages(domain_id);
CREATE INDEX pages_last_crawled_idx ON pages(last_crawled_at);
CREATE INDEX pages_ts_title_idx ON pages USING GIN(ts_title);
CREATE INDEX pages_ts_content_idx ON pages USING GIN(ts_content);

-- links between pages for ranking (pagerank-style)
CREATE TABLE links (
    id BIGSERIAL PRIMARY KEY,
    from_page_id BIGINT NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    to_page_id BIGINT REFERENCES pages(id) ON DELETE SET NULL,
    to_url TEXT NOT NULL,
    anchor_text TEXT,
    is_internal BOOLEAN DEFAULT FALSE,
    created_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE INDEX links_from_idx ON links(from_page_id);
CREATE INDEX links_to_idx ON links(to_page_id);
CREATE INDEX links_to_url_idx ON links(to_url);

-- crawl queue for pending urls
CREATE TABLE crawl_queue (
    id BIGSERIAL PRIMARY KEY,
    source_id INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    url TEXT NOT NULL UNIQUE,
    priority INTEGER DEFAULT 0,
    depth INTEGER DEFAULT 0,
    discovered_from_page_id BIGINT REFERENCES pages(id) ON DELETE SET NULL,
    status TEXT DEFAULT 'pending' CHECK (status IN ('pending', 'processing', 'completed', 'failed', 'skipped')),
    error_message TEXT,
    retry_count INTEGER DEFAULT 0,
    next_retry_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ DEFAULT NOW(),
    updated_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE INDEX crawl_queue_status_priority_idx ON crawl_queue(status, priority DESC, created_at);
CREATE INDEX crawl_queue_source_status_idx ON crawl_queue(source_id, status);

-- wikipedia-specific: categories for article organization
CREATE TABLE categories (
    id SERIAL PRIMARY KEY,
    source_id INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    parent_id INTEGER REFERENCES categories(id) ON DELETE SET NULL,
    UNIQUE(source_id, name)
);

CREATE INDEX categories_parent_idx ON categories(parent_id);

-- page to category mapping (many-to-many)
CREATE TABLE page_categories (
    page_id BIGINT NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    category_id INTEGER NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    PRIMARY KEY (page_id, category_id)
);

CREATE INDEX page_categories_category_idx ON page_categories(category_id);

-- page metadata for extensible key-value storage
CREATE TABLE page_metadata (
    page_id BIGINT NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    value JSONB NOT NULL,
    PRIMARY KEY (page_id, key)
);

-- search analytics (optional, for improving results)
CREATE TABLE search_queries (
    id BIGSERIAL PRIMARY KEY,
    query TEXT NOT NULL,
    result_count INTEGER,
    execution_time_ms INTEGER,
    created_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE INDEX search_queries_created_idx ON search_queries(created_at);

-- helper function: update updated_at timestamp
CREATE OR REPLACE FUNCTION update_updated_at()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = NOW();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER pages_updated_at
    BEFORE UPDATE ON pages
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();

CREATE TRIGGER sources_updated_at
    BEFORE UPDATE ON sources
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();

CREATE TRIGGER crawl_queue_updated_at
    BEFORE UPDATE ON crawl_queue
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();
