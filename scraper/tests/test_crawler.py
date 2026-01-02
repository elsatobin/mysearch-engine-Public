"""tests for web crawler."""

import pytest
from pytest_httpx import HTTPXMock

from scraper.config import CrawlerSettings
from scraper.crawler import WebCrawler


class TestWebCrawler:
    @pytest.fixture
    def crawler(self, crawler_settings: CrawlerSettings) -> WebCrawler:
        crawler = WebCrawler(settings=crawler_settings)
        yield crawler
        crawler.close()

    def test_crawl_success(self, httpx_mock: HTTPXMock, crawler: WebCrawler) -> None:
        httpx_mock.add_response(
            url="https://example.com/",
            html="""
            <!DOCTYPE html>
            <html>
            <head><title>Example Page</title></head>
            <body>
                <main>
                    <p>Hello world!</p>
                    <a href="/about">About</a>
                    <a href="https://external.com">External</a>
                </main>
            </body>
            </html>
            """,
        )

        page = crawler.crawl("https://example.com/")
        assert page is not None
        assert page.title == "Example Page"
        assert "Hello world" in page.content
        assert page.status_code == 200
        assert len(page.links) >= 1

    def test_crawl_not_html(self, httpx_mock: HTTPXMock, crawler: WebCrawler) -> None:
        httpx_mock.add_response(
            url="https://example.com/image.png",
            content=b"fake image data",
            headers={"content-type": "image/png"},
        )

        page = crawler.crawl("https://example.com/image.png")
        assert page is None

    def test_crawl_404(self, httpx_mock: HTTPXMock, crawler: WebCrawler) -> None:
        httpx_mock.add_response(
            url="https://example.com/missing",
            status_code=404,
        )

        page = crawler.crawl("https://example.com/missing")
        assert page is not None
        assert page.status_code == 404
        assert page.content == ""

    def test_crawl_allowed_domains(
        self, httpx_mock: HTTPXMock, crawler_settings: CrawlerSettings
    ) -> None:
        crawler = WebCrawler(
            settings=crawler_settings,
            allowed_domains=["allowed.com"],
        )
        try:
            page = crawler.crawl("https://notallowed.com/")
            assert page is None
        finally:
            crawler.close()

    def test_extract_links_absolute_and_relative(
        self, httpx_mock: HTTPXMock, crawler: WebCrawler
    ) -> None:
        httpx_mock.add_response(
            url="https://example.com/page",
            html="""
            <!DOCTYPE html>
            <html>
            <head><title>Links</title></head>
            <body>
                <a href="/relative">Relative</a>
                <a href="https://example.com/absolute">Absolute</a>
                <a href="#anchor">Anchor</a>
                <a href="javascript:void(0)">JS</a>
            </body>
            </html>
            """,
        )

        page = crawler.crawl("https://example.com/page")
        assert page is not None
        link_urls = [link.url for link in page.links]
        assert "https://example.com/relative" in link_urls
        assert "https://example.com/absolute" in link_urls
        anchor_links = [link for link in page.links if "#" in link.url]
        assert len(anchor_links) == 0

    def test_context_manager(self, crawler_settings: CrawlerSettings) -> None:
        with WebCrawler(settings=crawler_settings) as crawler:
            assert crawler is not None
