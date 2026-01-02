"""wikipedia api client for fetching articles."""

import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass
from typing import Any
from urllib.parse import urlparse

import structlog

from scraper.config import WikipediaSettings
from scraper.http import HttpClient, RateLimiter

log = structlog.get_logger()


@dataclass(frozen=True)
class WikiArticle:
    title: str
    url: str
    content: str
    excerpt: str
    categories: tuple[str, ...]
    links: tuple[str, ...]


class WikipediaClient:
    """client for wikipedia api."""

    def __init__(
        self,
        settings: WikipediaSettings | None = None,
        http_client: HttpClient | None = None,
    ) -> None:
        self.settings = settings or WikipediaSettings()
        self.base_url = f"https://{self.settings.language}.wikipedia.org"
        self.api_url = f"{self.base_url}/w/api.php"
        self._domain = urlparse(self.base_url).netloc

        if http_client is not None:
            self._http = http_client
            self._owns_client = False
        else:
            rate_limiter = RateLimiter(default_delay_ms=self.settings.delay_ms)
            self._http = HttpClient(
                user_agent=self.settings.user_agent,
                rate_limiter=rate_limiter,
            )
            self._owns_client = True

    def _api_request(self, params: dict[str, Any], rate_limit: bool = True) -> dict[str, Any]:
        params["format"] = "json"
        return self._http.get_json(
            self.api_url,
            params=params,
            rate_limit_domain=self._domain if rate_limit else None,
        )

    def get_random_articles(self, count: int = 10) -> list[str]:
        log.debug("wikipedia_random", count=count)
        data = self._api_request(
            {
                "action": "query",
                "list": "random",
                "rnnamespace": 0,
                "rnlimit": min(count, 500),
            }
        )
        return [article["title"] for article in data.get("query", {}).get("random", [])]

    def get_article(self, title: str) -> WikiArticle | None:
        articles = self.get_articles_batch([title])
        return articles[0] if articles else None

    def _fetch_single_batch(self, batch: list[str]) -> list[WikiArticle]:
        """fetch a single batch of articles with continuation handling."""
        page_data: dict[str, dict[str, Any]] = {}
        continue_params: dict[str, str] = {}

        while True:
            params: dict[str, Any] = {
                "action": "query",
                "titles": "|".join(batch),
                "prop": "extracts|info|links",
                "explaintext": True,
                "exsectionformat": "plain",
                "exlimit": "max",
                "inprop": "url",
                "pllimit": "max",
                "plnamespace": 0,
            }
            params.update(continue_params)

            data = self._api_request(params, rate_limit=False)

            for page_id, page in data.get("query", {}).get("pages", {}).items():
                if page_id not in page_data:
                    page_data[page_id] = dict(page)
                    page_data[page_id]["_links"] = list(page.get("links", []))
                else:
                    if "extract" in page:
                        page_data[page_id]["extract"] = page["extract"]
                    if "links" in page:
                        page_data[page_id]["_links"].extend(page["links"])

            if "continue" not in data:
                break
            continue_params = data["continue"]

        articles: list[WikiArticle] = []
        for page in page_data.values():
            if "missing" in page:
                continue

            content = page.get("extract", "")
            if not content:
                continue

            excerpt = content[:500]
            title = page.get("title", "")
            links = tuple(link["title"] for link in page.get("_links", []))

            article = WikiArticle(
                title=title,
                url=page.get("fullurl", f"{self.base_url}/wiki/{title.replace(' ', '_')}"),
                content=content,
                excerpt=excerpt,
                categories=(),
                links=links,
            )
            articles.append(article)

        return articles

    def get_articles_batch(
        self, titles: list[str], batch_size: int = 20, max_workers: int = 4
    ) -> list[WikiArticle]:
        """fetch multiple articles in concurrent batches with throttling."""
        if not titles:
            return []

        batches = [titles[i : i + batch_size] for i in range(0, len(titles), batch_size)]
        log.info("concurrent_fetch_start", batches=len(batches), titles=len(titles), workers=max_workers)

        all_articles: list[WikiArticle] = []

        with ThreadPoolExecutor(max_workers=max_workers) as executor:
            futures: dict[Any, int] = {}
            for i, batch in enumerate(batches):
                futures[executor.submit(self._fetch_single_batch, batch)] = i
                time.sleep(0.05)

            completed = 0
            for future in as_completed(futures):
                try:
                    batch_articles = future.result()
                    all_articles.extend(batch_articles)
                except Exception as e:
                    log.warning("batch_failed", error=str(e), batch_idx=futures[future])
                completed += 1
                if completed % 10 == 0 or completed == len(batches):
                    log.info("batch_progress", completed=completed, total=len(batches))

        return all_articles

    def get_category_members(self, category: str, limit: int = 50) -> list[str]:
        log.debug("wikipedia_category_members", category=category, limit=limit)
        data = self._api_request(
            {
                "action": "query",
                "list": "categorymembers",
                "cmtitle": f"Category:{category}",
                "cmtype": "page",
                "cmlimit": min(limit, 500),
            }
        )
        return [member["title"] for member in data.get("query", {}).get("categorymembers", [])]

    def search_articles(self, query: str, limit: int = 20) -> list[str]:
        log.debug("wikipedia_search", query=query, limit=limit)
        data = self._api_request(
            {
                "action": "query",
                "list": "search",
                "srsearch": query,
                "srlimit": min(limit, 500),
            }
        )
        return [result["title"] for result in data.get("query", {}).get("search", [])]

    def get_links_from_article(self, title: str, limit: int = 100) -> list[str]:
        log.debug("wikipedia_links", title=title, limit=limit)
        data = self._api_request(
            {
                "action": "query",
                "titles": title,
                "prop": "links",
                "pllimit": min(limit, 500),
                "plnamespace": 0,
            }
        )

        pages = data.get("query", {}).get("pages", {})
        if not pages:
            return []

        page = next(iter(pages.values()))
        return [link["title"] for link in page.get("links", [])]

    def close(self) -> None:
        if self._owns_client:
            self._http.close()

    def __enter__(self) -> "WikipediaClient":
        return self

    def __exit__(self, *args: object) -> None:
        self.close()
