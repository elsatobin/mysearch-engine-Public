"""tests for http client."""

import httpx
from pytest_httpx import HTTPXMock

from scraper.http import HttpClient, RateLimiter


class TestRateLimiter:
    def test_wait_no_previous_request(self) -> None:
        limiter = RateLimiter(default_delay_ms=100)
        limiter.wait("example.com")

    def test_set_delay(self) -> None:
        limiter = RateLimiter(default_delay_ms=1000)
        limiter.set_delay("fast.com", 10)
        assert limiter._domain_delays["fast.com"] == 10


class TestHttpClient:
    def test_get_success(self, httpx_mock: HTTPXMock) -> None:
        httpx_mock.add_response(
            url="https://example.com/test",
            json={"status": "ok"},
        )

        client = HttpClient(user_agent="TestBot/1.0")
        try:
            response = client.get("https://example.com/test")
            assert response.status_code == 200
            assert response.json() == {"status": "ok"}
        finally:
            client.close()

    def test_get_json(self, httpx_mock: HTTPXMock) -> None:
        httpx_mock.add_response(
            url="https://example.com/api",
            json={"data": [1, 2, 3]},
        )

        client = HttpClient(user_agent="TestBot/1.0")
        try:
            data = client.get_json("https://example.com/api")
            assert data == {"data": [1, 2, 3]}
        finally:
            client.close()

    def test_get_with_params(self, httpx_mock: HTTPXMock) -> None:
        httpx_mock.add_response(
            url=httpx.URL("https://example.com/search", params={"q": "test"}),
            json={"results": []},
        )

        client = HttpClient(user_agent="TestBot/1.0")
        try:
            data = client.get_json("https://example.com/search", params={"q": "test"})
            assert data == {"results": []}
        finally:
            client.close()

    def test_context_manager(self, httpx_mock: HTTPXMock) -> None:
        httpx_mock.add_response(url="https://example.com/")

        with HttpClient(user_agent="TestBot/1.0") as client:
            response = client.get("https://example.com/")
            assert response.status_code == 200
