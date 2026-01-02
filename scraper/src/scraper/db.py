"""database connection and operations."""

from collections.abc import Iterator
from contextlib import contextmanager
from typing import Any

import psycopg
import structlog
from psycopg.rows import dict_row

from scraper.config import DatabaseSettings

log = structlog.get_logger()


class Database:
    def __init__(self, settings: DatabaseSettings) -> None:
        self.settings = settings
        self._conn: psycopg.Connection[dict[str, Any]] | None = None

    def connect(self) -> None:
        if self._conn is None or self._conn.closed:
            log.info("database_connect", database=self.settings.database)
            self._conn = psycopg.connect(
                self.settings.dsn(),
                row_factory=dict_row,
            )

    def close(self) -> None:
        if self._conn is not None and not self._conn.closed:
            log.info("database_close")
            self._conn.close()

    @property
    def conn(self) -> psycopg.Connection[dict[str, Any]]:
        if self._conn is None or self._conn.closed:
            self.connect()
        if self._conn is None:
            raise RuntimeError("failed to connect to database")
        return self._conn

    @contextmanager
    def transaction(self) -> Iterator[psycopg.Cursor[dict[str, Any]]]:
        with self.conn.cursor() as cur:
            try:
                yield cur
                self.conn.commit()
            except Exception:
                self.conn.rollback()
                raise

    def __enter__(self) -> "Database":
        self.connect()
        return self

    def __exit__(self, *args: object) -> None:
        self.close()

    def get_or_create_source(
        self, name: str, base_url: str, source_type: str
    ) -> int:
        with self.transaction() as cur:
            cur.execute(
                """
                INSERT INTO sources (name, base_url, source_type)
                VALUES (%s, %s, %s)
                ON CONFLICT (name) DO UPDATE SET name = EXCLUDED.name
                RETURNING id
                """,
                (name, base_url, source_type),
            )
            row = cur.fetchone()
            if row is None:
                raise RuntimeError(f"failed to get or create source: {name}")
            log.info("source_created", name=name, source_id=row["id"])
            return int(row["id"])

    def upsert_page(
        self,
        source_id: int,
        url: str,
        title: str | None,
        content: str | None,
        excerpt: str | None = None,
        language: str = "en",
    ) -> int:
        with self.transaction() as cur:
            cur.execute(
                """
                INSERT INTO pages (source_id, url, title, content, excerpt, language, last_crawled_at)
                VALUES (%s, %s, %s, %s, %s, %s, NOW())
                ON CONFLICT (url) DO UPDATE SET
                    title = EXCLUDED.title,
                    content = EXCLUDED.content,
                    excerpt = EXCLUDED.excerpt,
                    language = EXCLUDED.language,
                    last_crawled_at = NOW(),
                    updated_at = NOW()
                RETURNING id
                """,
                (source_id, url, title, content, excerpt, language),
            )
            row = cur.fetchone()
            if row is None:
                raise RuntimeError(f"failed to upsert page: {url}")
            return int(row["id"])

    def add_to_crawl_queue(
        self,
        source_id: int,
        url: str,
        priority: int = 0,
        depth: int = 0,
        discovered_from_page_id: int | None = None,
    ) -> None:
        with self.transaction() as cur:
            cur.execute(
                """
                INSERT INTO crawl_queue (source_id, url, priority, depth, discovered_from_page_id)
                VALUES (%s, %s, %s, %s, %s)
                ON CONFLICT (url) DO NOTHING
                """,
                (source_id, url, priority, depth, discovered_from_page_id),
            )

    def get_next_from_queue(self, source_id: int) -> dict[str, Any] | None:
        with self.transaction() as cur:
            cur.execute(
                """
                UPDATE crawl_queue
                SET status = 'processing', updated_at = NOW()
                WHERE id = (
                    SELECT id FROM crawl_queue
                    WHERE source_id = %s AND status = 'pending'
                    ORDER BY priority DESC, created_at
                    LIMIT 1
                    FOR UPDATE SKIP LOCKED
                )
                RETURNING id, url, depth
                """,
                (source_id,),
            )
            return cur.fetchone()

    def mark_queue_completed(self, queue_id: int) -> None:
        with self.transaction() as cur:
            cur.execute(
                "UPDATE crawl_queue SET status = 'completed' WHERE id = %s",
                (queue_id,),
            )

    def mark_queue_failed(self, queue_id: int, error: str) -> None:
        with self.transaction() as cur:
            cur.execute(
                """
                UPDATE crawl_queue
                SET status = 'failed', error_message = %s, retry_count = retry_count + 1
                WHERE id = %s
                """,
                (error, queue_id),
            )

    def page_exists(self, url: str) -> bool:
        with self.conn.cursor() as cur:
            cur.execute("SELECT 1 FROM pages WHERE url = %s", (url,))
            return cur.fetchone() is not None

    def get_queue_stats(self, source_id: int) -> dict[str, int]:
        with self.conn.cursor() as cur:
            cur.execute(
                """
                SELECT status, COUNT(*) as count
                FROM crawl_queue
                WHERE source_id = %s
                GROUP BY status
                """,
                (source_id,),
            )
            stats: dict[str, int] = {}
            for row in cur.fetchall():
                stats[row["status"]] = row["count"]
            return stats

    def get_page_count(self, source_id: int | None = None) -> int:
        with self.conn.cursor() as cur:
            if source_id is not None:
                cur.execute(
                    "SELECT COUNT(*) as count FROM pages WHERE source_id = %s",
                    (source_id,),
                )
            else:
                cur.execute("SELECT COUNT(*) as count FROM pages")
            row = cur.fetchone()
            return int(row["count"]) if row else 0

    def get_page_id_by_url(self, url: str) -> int | None:
        with self.conn.cursor() as cur:
            cur.execute("SELECT id FROM pages WHERE url = %s", (url,))
            row = cur.fetchone()
            return int(row["id"]) if row is not None else None

    def store_links(
        self,
        from_page_id: int,
        links: list[tuple[str, str | None]],
        from_url: str,
    ) -> int:
        """store links from a page. links is a list of (url, anchor_text) tuples.
        returns count of links stored."""
        if not links:
            return 0

        from urllib.parse import urlparse

        from_domain = urlparse(from_url).netloc

        stored = 0
        with self.transaction() as cur:
            for to_url, anchor_text in links:
                to_domain = urlparse(to_url).netloc
                is_internal = to_domain == from_domain

                to_page_id = self.get_page_id_by_url(to_url)

                cur.execute(
                    """
                    INSERT INTO links (from_page_id, to_page_id, to_url, anchor_text, is_internal)
                    VALUES (%s, %s, %s, %s, %s)
                    ON CONFLICT DO NOTHING
                    """,
                    (from_page_id, to_page_id, to_url, anchor_text, is_internal),
                )
                stored += 1

        return stored

    def resolve_pending_link_targets(self) -> int:
        """resolve to_page_id for links where target page now exists.
        returns count of links updated."""
        with self.transaction() as cur:
            cur.execute(
                """
                UPDATE links l
                SET to_page_id = p.id
                FROM pages p
                WHERE l.to_page_id IS NULL
                  AND l.to_url = p.url
                """
            )
            return cur.rowcount if cur.rowcount is not None else 0
