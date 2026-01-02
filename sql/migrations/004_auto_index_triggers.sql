-- auto-indexing triggers for pages table
-- automatically updates search index when pages are inserted/updated/deleted

-- function to mark a page as needing reindexing
CREATE OR REPLACE FUNCTION search_mark_dirty()
RETURNS TRIGGER AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        -- remove from search index on delete
        DELETE FROM search_postings WHERE page_id = OLD.id;
        DELETE FROM search_doc_stats WHERE page_id = OLD.id;
        RETURN OLD;
    END IF;

    -- for insert/update, mark as dirty by removing old index data
    -- the actual reindexing happens via search_index_new_pages()
    IF TG_OP = 'UPDATE' THEN
        DELETE FROM search_postings WHERE page_id = NEW.id;
        DELETE FROM search_doc_stats WHERE page_id = NEW.id;
    END IF;

    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

-- trigger on pages table
CREATE TRIGGER pages_search_index_trigger
    AFTER INSERT OR UPDATE OF title, content OR DELETE ON pages
    FOR EACH ROW EXECUTE FUNCTION search_mark_dirty();

-- function to update term doc_freq after posting deletions
CREATE OR REPLACE FUNCTION search_update_term_freq()
RETURNS TRIGGER AS $$
BEGIN
    -- decrement doc_freq for the term
    UPDATE search_terms 
    SET doc_freq = GREATEST(0, doc_freq - 1)
    WHERE id = OLD.term_id;
    
    RETURN OLD;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER postings_term_freq_trigger
    AFTER DELETE ON search_postings
    FOR EACH ROW EXECUTE FUNCTION search_update_term_freq();

-- view for pages needing indexing
CREATE OR REPLACE VIEW search_pending_pages AS
SELECT p.id, p.url, p.title
FROM pages p
LEFT JOIN search_doc_stats s ON p.id = s.page_id
WHERE s.page_id IS NULL
AND (p.title IS NOT NULL OR p.content IS NOT NULL);


