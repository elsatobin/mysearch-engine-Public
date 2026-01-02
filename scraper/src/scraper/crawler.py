"""web crawler for general websites."""

from dataclasses import dataclass
from urllib.parse import urljoin, urlparse

import httpx
import structlog
from bs4 import BeautifulSoup

from scraper.config import CrawlerSettings
from scraper.http import HttpClient, RateLimiter

log = structlog.get_logger()


@dataclass(frozen=True)
class PageLink:
    url: str
    anchor_text: str | None


@dataclass(frozen=True)
class CrawledPage:
    url: str
    title: str | None
    content: str
    excerpt: str
    links: tuple[PageLink, ...]
    status_code: int


class WebCrawler:
    """general purpose web crawler."""

    def __init__(
        self,
        settings: CrawlerSettings | None = None,
        allowed_domains: list[str] | None = None,
        http_client: HttpClient | None = None,
    ) -> None:
        self.settings = settings or CrawlerSettings()
        self.allowed_domains = allowed_domains or []

        if http_client is not None:
            self._http = http_client
            self._owns_client = False
        else:
            rate_limiter = RateLimiter(default_delay_ms=self.settings.delay_ms)
            self._http = HttpClient(
                user_agent=self.settings.user_agent,
                timeout=self.settings.timeout_seconds,
                max_retries=self.settings.max_retries,
                rate_limiter=rate_limiter,
            )
            self._owns_client = True

    def _is_allowed(self, url: str) -> bool:
        if not self.allowed_domains:
            return True
        parsed = urlparse(url)
        return any(
            parsed.netloc == domain or parsed.netloc.endswith(f".{domain}")
            for domain in self.allowed_domains
        )

    def _extract_text(self, soup: BeautifulSoup) -> str:
        for element in soup(["script", "style", "nav", "header", "footer", "aside"]):
            element.decompose()

        main = soup.find("main") or soup.find("article") or soup.find("body")
        if main is None:
            return ""

        text = main.get_text(separator=" ", strip=True)
        lines = [line.strip() for line in text.splitlines() if line.strip()]
        return " ".join(lines)

    def _extract_links(self, soup: BeautifulSoup, base_url: str) -> tuple[PageLink, ...]:
        links: dict[str, PageLink] = {}
        for anchor in soup.find_all("a", href=True):
            href = anchor["href"]
            if isinstance(href, list):
                href = href[0]
            if href.startswith("#") or href.startswith("javascript:"):
                continue
            absolute_url = urljoin(base_url, href)
            parsed = urlparse(absolute_url)
            if parsed.scheme in ("http", "https"):
                clean_url = f"{parsed.scheme}://{parsed.netloc}{parsed.path}"
                if parsed.query:
                    clean_url += f"?{parsed.query}"

                anchor_text = anchor.get_text(strip=True)
                if len(anchor_text) > 500:
                    anchor_text = anchor_text[:500]
                anchor_text = anchor_text if anchor_text else None

                if clean_url not in links:
                    links[clean_url] = PageLink(url=clean_url, anchor_text=anchor_text)

        return tuple(links.values())

    def crawl(self, url: str) -> CrawledPage | None:
        if not self._is_allowed(url):
            log.debug("crawl_not_allowed", url=url)
            return None

        parsed = urlparse(url)
        domain = parsed.netloc

        try:
            response = self._http.get(url, rate_limit_domain=domain)
        except httpx.RequestError as e:
            log.warning("crawl_request_error", url=url, error=str(e))
            return None

        if response.status_code != 200:
            log.debug("crawl_bad_status", url=url, status=response.status_code)
            return CrawledPage(
                url=url,
                title=None,
                content="",
                excerpt="",
                links=(),
                status_code=response.status_code,
            )

        content_type = response.headers.get("content-type", "")
        if "text/html" not in content_type:
            log.debug("crawl_not_html", url=url, content_type=content_type)
            return None

        content_length = len(response.content)
        if content_length > self.settings.max_content_length:
            log.debug("crawl_too_large", url=url, size=content_length)
            return None

        soup = BeautifulSoup(response.text, "lxml")

        title_tag = soup.find("title")
        title = title_tag.get_text(strip=True) if title_tag else None

        content = self._extract_text(soup)
        excerpt = content[:500] if content else ""
        links = self._extract_links(soup, url)

        log.info("crawl_success", url=url, title=title, links=len(links))
        return CrawledPage(
            url=str(response.url),
            title=title,
            content=content,
            excerpt=excerpt,
            links=links,
            status_code=response.status_code,
        )

    def close(self) -> None:
        if self._owns_client:
            self._http.close()

    def __enter__(self) -> "WebCrawler":
        return self

    def __exit__(self, *args: object) -> None:
        self.close()
