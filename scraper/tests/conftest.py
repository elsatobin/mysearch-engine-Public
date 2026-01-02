"""pytest fixtures."""

import pytest

from scraper.config import CrawlerSettings, WikipediaSettings
from scraper.http import HttpClient, RateLimiter


@pytest.fixture
def rate_limiter() -> RateLimiter:
    return RateLimiter(default_delay_ms=0)


@pytest.fixture
def wikipedia_settings() -> WikipediaSettings:
    return WikipediaSettings(language="en", delay_ms=0)


@pytest.fixture
def crawler_settings() -> CrawlerSettings:
    return CrawlerSettings(delay_ms=0, timeout_seconds=5.0, max_retries=1)


@pytest.fixture
def http_client(rate_limiter: RateLimiter) -> HttpClient:
    client = HttpClient(
        user_agent="TestBot/1.0",
        timeout=5.0,
        max_retries=1,
        rate_limiter=rate_limiter,
    )
    yield client
    client.close()
