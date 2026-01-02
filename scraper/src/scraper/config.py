"""configuration management."""

from pydantic import Field
from pydantic_settings import BaseSettings, SettingsConfigDict


class DatabaseSettings(BaseSettings):
    model_config = SettingsConfigDict(env_prefix="PG")

    host: str = "localhost"
    port: int = 28818
    user: str = ""
    database: str = Field(default="search_engine", alias="PGDATABASE")
    password: str = ""

    def dsn(self) -> str:
        parts = [f"host={self.host}", f"port={self.port}", f"dbname={self.database}"]
        if self.user:
            parts.append(f"user={self.user}")
        if self.password:
            parts.append(f"password={self.password}")
        return " ".join(parts)


class WikipediaSettings(BaseSettings):
    model_config = SettingsConfigDict(env_prefix="WIKI_")

    language: str = "en"
    delay_ms: int = 50
    user_agent: str = "SearchEngineCrawler/0.1 (https://github.com/karol-broda/search-engine; educational project)"


class CrawlerSettings(BaseSettings):
    model_config = SettingsConfigDict(env_prefix="CRAWLER_")

    delay_ms: int = 1000
    max_content_length: int = 10_000_000
    timeout_seconds: float = 30.0
    max_retries: int = 3
    user_agent: str = "SearchEngineCrawler/0.1 (https://github.com/karol-broda/search-engine; educational project)"


class Settings(BaseSettings):
    db: DatabaseSettings = Field(default_factory=DatabaseSettings)
    wikipedia: WikipediaSettings = Field(default_factory=WikipediaSettings)
    crawler: CrawlerSettings = Field(default_factory=CrawlerSettings)


def get_settings() -> Settings:
    return Settings()
