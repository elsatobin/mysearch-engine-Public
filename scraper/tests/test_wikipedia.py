"""tests for wikipedia client."""

import pytest
from pytest_httpx import HTTPXMock

from scraper.config import WikipediaSettings
from scraper.wikipedia import WikipediaClient


class TestWikipediaClient:
    @pytest.fixture
    def client(self, wikipedia_settings: WikipediaSettings) -> WikipediaClient:
        client = WikipediaClient(settings=wikipedia_settings)
        yield client
        client.close()

    def test_get_random_articles(self, httpx_mock: HTTPXMock, client: WikipediaClient) -> None:
        httpx_mock.add_response(
            json={
                "query": {
                    "random": [
                        {"title": "Article 1"},
                        {"title": "Article 2"},
                    ]
                }
            }
        )

        titles = client.get_random_articles(count=2)
        assert titles == ["Article 1", "Article 2"]

    def test_get_article(self, httpx_mock: HTTPXMock, client: WikipediaClient) -> None:
        httpx_mock.add_response(
            json={
                "query": {
                    "pages": {
                        "123": {
                            "title": "Python (programming language)",
                            "fullurl": "https://en.wikipedia.org/wiki/Python_(programming_language)",
                            "extract": "Python is a high-level programming language.",
                            "categories": [
                                {"title": "Category:Programming languages"},
                            ],
                        }
                    }
                }
            }
        )

        article = client.get_article("Python (programming language)")
        assert article is not None
        assert article.title == "Python (programming language)"
        assert "Python is a high-level" in article.content
        assert "Programming languages" in article.categories

    def test_get_article_missing(self, httpx_mock: HTTPXMock, client: WikipediaClient) -> None:
        httpx_mock.add_response(
            json={
                "query": {
                    "pages": {
                        "-1": {
                            "missing": True,
                        }
                    }
                }
            }
        )

        article = client.get_article("Nonexistent Page XYZ123")
        assert article is None

    def test_get_category_members(self, httpx_mock: HTTPXMock, client: WikipediaClient) -> None:
        httpx_mock.add_response(
            json={
                "query": {
                    "categorymembers": [
                        {"title": "Python"},
                        {"title": "JavaScript"},
                    ]
                }
            }
        )

        members = client.get_category_members("Programming_languages", limit=10)
        assert members == ["Python", "JavaScript"]

    def test_search_articles(self, httpx_mock: HTTPXMock, client: WikipediaClient) -> None:
        httpx_mock.add_response(
            json={
                "query": {
                    "search": [
                        {"title": "Python"},
                        {"title": "Python (programming language)"},
                    ]
                }
            }
        )

        results = client.search_articles("python programming")
        assert len(results) == 2
        assert "Python" in results

    def test_context_manager(self, wikipedia_settings: WikipediaSettings) -> None:
        with WikipediaClient(settings=wikipedia_settings) as client:
            assert client is not None
