"""http client with retries and rate limiting."""

import time
from typing import Any

import httpx
import structlog
from tenacity import (
    retry,
    retry_if_exception_type,
    stop_after_attempt,
    wait_exponential,
)

log = structlog.get_logger()


class RateLimiter:
    """simple per-domain rate limiter."""

    def __init__(self, default_delay_ms: int = 1000) -> None:
        self.default_delay_ms = default_delay_ms
        self._last_request: dict[str, float] = {}
        self._domain_delays: dict[str, int] = {}

    def set_delay(self, domain: str, delay_ms: int) -> None:
        self._domain_delays[domain] = delay_ms

    def wait(self, domain: str) -> None:
        delay_ms = self._domain_delays.get(domain, self.default_delay_ms)
        last_time = self._last_request.get(domain, 0)
        elapsed = time.time() - last_time
        wait_time = delay_ms / 1000.0 - elapsed
        if wait_time > 0:
            time.sleep(wait_time)
        self._last_request[domain] = time.time()


class HttpClient:
    """http client with retries, rate limiting, and logging."""

    def __init__(
        self,
        user_agent: str,
        timeout: float = 30.0,
        max_retries: int = 3,
        rate_limiter: RateLimiter | None = None,
    ) -> None:
        self.user_agent = user_agent
        self.timeout = timeout
        self.max_retries = max_retries
        self.rate_limiter = rate_limiter or RateLimiter()
        self._client: httpx.Client | None = None

    @property
    def client(self) -> httpx.Client:
        if self._client is None or self._client.is_closed:
            self._client = httpx.Client(
                timeout=self.timeout,
                follow_redirects=True,
                headers={
                    "User-Agent": self.user_agent,
                    "Accept": "application/json, text/html, */*",
                    "Accept-Language": "en-US,en;q=0.9",
                    "Accept-Encoding": "gzip, deflate",
                },
            )
        return self._client

    @retry(
        retry=retry_if_exception_type((httpx.TimeoutException, httpx.NetworkError, httpx.RemoteProtocolError)),
        stop=stop_after_attempt(5),
        wait=wait_exponential(multiplier=1, min=2, max=30),
        reraise=True,
    )
    def get(
        self,
        url: str,
        params: dict[str, Any] | None = None,
        rate_limit_domain: str | None = None,
    ) -> httpx.Response:
        if rate_limit_domain is not None:
            self.rate_limiter.wait(rate_limit_domain)

        log.debug("http_get", url=url, params=params)
        response = self.client.get(url, params=params)
        log.debug(
            "http_response",
            url=url,
            status=response.status_code,
            content_length=len(response.content),
        )
        return response

    def get_json(
        self,
        url: str,
        params: dict[str, Any] | None = None,
        rate_limit_domain: str | None = None,
    ) -> dict[str, Any]:
        response = self.get(url, params, rate_limit_domain)
        response.raise_for_status()
        result: dict[str, Any] = response.json()
        return result

    def close(self) -> None:
        if self._client is not None and not self._client.is_closed:
            self._client.close()

    def __enter__(self) -> "HttpClient":
        return self

    def __exit__(self, *args: object) -> None:
        self.close()
