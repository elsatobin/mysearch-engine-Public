# search-engine monorepo commands

default:
    @just --list

# postgres extension (rust/pgrx)
[group('ext')]
ext-init:
    cargo pgrx init --pg18 download

[group('ext')]
ext-check:
    cd extension && cargo check

[group('ext')]
ext-build:
    cd extension && cargo pgrx package

[group('ext')]
ext-test:
    cd extension && cargo pgrx test

[group('ext')]
ext-run:
    cd extension && cargo pgrx run

# scraper (python/uv)
[group('python')]
scraper-sync:
    cd scraper && uv sync

[group('python')]
scraper-wiki count="50":
    cd scraper && uv run python -m scraper.main wikipedia --max-articles {{count}}

[group('python')]
scraper-web urls *ARGS:
    cd scraper && uv run python -m scraper.main web --urls {{urls}} {{ARGS}}

[group('python')]
scraper-test *ARGS:
    cd scraper && uv run pytest {{ARGS}}

[group('python')]
scraper-test-cov:
    cd scraper && uv run pytest --cov --cov-report=term-missing

[group('python')]
scraper-lint:
    cd scraper && uv run ruff check src tests

[group('python')]
scraper-fmt:
    cd scraper && uv run ruff format src tests

[group('python')]
scraper-typecheck:
    cd scraper && uv run mypy src

[group('web')]
web-install:
    cd web && bun install

[group('web')]
web-dev:
    cd web && bun run dev

[group('web')]
web-build:
    cd web && bun run build

# postgres
[group('db')]
db-init:
    initdb -D ./data/postgres

[group('db')]
db-reset:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "DROP SCHEMA public CASCADE; CREATE SCHEMA public; DROP TABLE IF EXISTS schema_migrations;"

[group('db')]
db-migrate:
    ./scripts/migrate -H localhost -p 28818 up

[group('db')]
db-migrate-status:
    ./scripts/migrate -H localhost -p 28818 status

[group('db')]
db-migrate-create name:
    ./scripts/migrate create {{name}}

[group('db')]
db-psql:
    psql -h localhost -p 28818 -U $USER -d search_engine

[group('db')]
db-start:
    pg_ctl -D ./data/postgres -l ./data/postgres.log start

[group('db')]
db-stop:
    pg_ctl -D ./data/postgres stop

[group('db')]
db-status:
    pg_ctl -D ./data/postgres status

# search operations
[group('search')]
search-build:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT * FROM search_build_index();"

[group('search')]
search-index-new:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT * FROM search_index_new_pages();"

[group('search')]
search-vacuum:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT * FROM search_vacuum();"

[group('search')]
search-stats:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT * FROM search_index_stats();"

[group('search')]
search-pagerank:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT * FROM compute_pagerank();"

[group('search')]
search-pagerank-stats:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT * FROM pagerank_stats();"

[group('search')]
search-test query:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT page_id, title, ROUND(score::numeric, 4) as score FROM search('{{query}}', 10);"

[group('search')]
search-test-timed query:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT page_id, title, ROUND(score::numeric, 4) as score, search_time_us FROM search_timed('{{query}}', 10);"

[group('search')]
search-explain query:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT * FROM search_explain('{{query}}');"

[group('search')]
search-config:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT * FROM search_config();"

# in-memory search (sub-millisecond)
[group('search')]
search-mem query:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT page_id, title, ROUND(score::numeric, 4) as score FROM search_mem('{{query}}', 10);"

[group('search')]
search-mem-timed query:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT page_id, title, ROUND(score::numeric, 4) as score, search_time_us, was_cached FROM search_mem_timed('{{query}}', 10);"

# benchmark: runs same query twice in one session to show cached vs uncached
[group('search')]
search-mem-bench query:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT '--- first call (loads index) ---' as info; SELECT page_id, title, ROUND(score::numeric, 4) as score, search_time_us, was_cached FROM search_mem_timed('{{query}}', 5); SELECT '--- second call (cached) ---' as info; SELECT page_id, title, ROUND(score::numeric, 4) as score, search_time_us, was_cached FROM search_mem_timed('{{query}}', 5);"

[group('search')]
search-mem-reload:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT * FROM search_mem_reload();"

[group('search')]
search-mem-stats:
    psql -h localhost -p 28818 -U $USER -d search_engine -c "SELECT * FROM search_mem_stats();"

[group('search')]
rebuild count="100":
    just scraper-wiki {{count}}
    just search-build
    just search-pagerank

