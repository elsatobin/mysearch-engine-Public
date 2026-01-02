"""tests for configuration."""

from scraper.config import (
    CrawlerSettings,
    DatabaseSettings,
    Settings,
    WikipediaSettings,
    get_settings,
)


class TestDatabaseSettings:
    def test_defaults(self) -> None:
        settings = DatabaseSettings()
        assert settings.host == "localhost"
        assert settings.port == 28818
        assert settings.database == "search_engine"

    def test_dsn(self) -> None:
        settings = DatabaseSettings(host="db.example.com", port=5432, user="test")
        dsn = settings.dsn()
        assert "host=db.example.com" in dsn
        assert "port=5432" in dsn
        assert "user=test" in dsn


class TestWikipediaSettings:
    def test_defaults(self) -> None:
        settings = WikipediaSettings()
        assert settings.language == "en"
        assert settings.delay_ms == 50


class TestCrawlerSettings:
    def test_defaults(self) -> None:
        settings = CrawlerSettings()
        assert settings.delay_ms == 1000
        assert settings.max_retries == 3


class TestSettings:
    def test_nested_settings(self) -> None:
        settings = Settings()
        assert settings.db is not None
        assert settings.wikipedia is not None
        assert settings.crawler is not None

    def test_get_settings(self) -> None:
        settings = get_settings()
        assert isinstance(settings, Settings)
