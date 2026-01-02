# Search Engine Scraper

Wikipedia and web scraper for the search engine.

## Usage

```bash
# crawl wikipedia
uv run scraper wikipedia --max-articles 50

# crawl web
uv run scraper web --urls https://example.com --max-pages 100
```

## Development

```bash
uv sync
uv run pytest
uv run ruff check src tests
uv run mypy src
```

