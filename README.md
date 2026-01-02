search engine

a postgres based search engine with a rust extension for bm25 scoring and pagerank, a python scraper for wikipedia and the web, and a react frontend.

the idea is that all the indexing and search logic lives inside postgres as an extension. the scraper puts pages into the database, and the extension indexes them and serves search queries. the frontend talks to an elysia api which runs sql against postgres.

## components

`extension/` is a rust pgrx extension implementing bm25, pagerank, and an in memory index for sub millisecond search

`scraper/` is a python scraper using httpx and beautifulsoup, can crawl wikipedia or arbitrary urls

`web/` is a bun/elysia backend with a react frontend using jotai and tanstack query

`sql/` has the database migrations

## getting started

you need nix with flakes. run `nix develop` to get rust, python, bun, postgres, and all the native deps.

run `just` to see available commands. they are grouped by component.

## how search works

the extension maintains an inverted index mapping tokens to documents. at query time it tokenizes the query, looks up posting lists for each term, computes bm25 scores, combines with pagerank, and returns top k results.

there is also an in memory index that loads everything into postgres backend memory on first query, giving sub millisecond response times after the initial load.
