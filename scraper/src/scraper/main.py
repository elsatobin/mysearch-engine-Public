"""main entry point for the scraper."""

import argparse
import sys

import structlog

from scraper.config import get_settings
from scraper.crawler import WebCrawler
from scraper.db import Database
from scraper.logging import setup_logging
from scraper.wikipedia import WikipediaClient

log = structlog.get_logger()


def crawl_wikipedia(
    db: Database,
    client: WikipediaClient,
    seed_categories: list[str],
    max_articles: int,
) -> int:
    """crawl wikipedia starting from seed categories. returns count of crawled articles."""
    source_id = db.get_or_create_source(
        name=f"wikipedia_{client.settings.language}",
        base_url=client.base_url,
        source_type="wikipedia",
    )

    log.info("wikipedia_seed", source_id=source_id, categories=seed_categories)

    article_titles: set[str] = set()
    per_category_limit = max(50, max_articles // len(seed_categories) + 1)
    for category in seed_categories:
        titles = client.get_category_members(category, limit=per_category_limit)
        article_titles.update(titles)
        log.info("category_loaded", category=category, count=len(titles))

    if not article_titles:
        log.warning("no_articles_found", action="fetching_random")
        article_titles.update(client.get_random_articles(count=max_articles))

    titles_to_fetch = list(article_titles)[:max_articles]
    log.info("seed_articles", total=len(article_titles), fetching=len(titles_to_fetch))

    log.info("batch_fetch_start", count=len(titles_to_fetch))
    articles = client.get_articles_batch(titles_to_fetch)
    log.info("batch_fetch_complete", fetched=len(articles))

    crawled = 0
    for article in articles:
        if db.page_exists(article.url):
            log.debug("article_exists", title=article.title)
            continue

        page_id = db.upsert_page(
            source_id=source_id,
            url=article.url,
            title=article.title,
            content=article.content,
            excerpt=article.excerpt,
            language=client.settings.language,
        )

        if article.links:
            link_data = [
                (
                    f"{client.base_url}/wiki/{link_title.replace(' ', '_')}",
                    link_title,
                )
                for link_title in article.links
            ]
            links_stored = db.store_links(page_id, link_data, article.url)
            log.debug("links_stored", count=links_stored, page_id=page_id)

        crawled += 1
        if crawled % 25 == 0 or crawled == len(articles):
            log.info("articles_stored", progress=f"{crawled}/{len(articles)}")

    resolved = db.resolve_pending_link_targets()
    log.info("links_resolved", count=resolved)

    log.info("wikipedia_complete", crawled=crawled)
    return crawled


def crawl_web(
    db: Database,
    crawler: WebCrawler,
    seed_urls: list[str],
    max_pages: int,
    max_depth: int,
) -> int:
    """crawl web starting from seed urls. returns count of crawled pages."""
    if not seed_urls:
        log.error("no_seed_urls")
        return 0

    source_id = db.get_or_create_source(
        name="web",
        base_url=seed_urls[0],
        source_type="web",
    )

    log.info("web_seed", source_id=source_id, urls=seed_urls)

    for url in seed_urls:
        db.add_to_crawl_queue(source_id, url, priority=100, depth=0)

    crawled = 0
    while crawled < max_pages:
        queue_item = db.get_next_from_queue(source_id)
        if queue_item is None:
            log.info("queue_empty")
            break

        url = queue_item["url"]
        depth = queue_item["depth"]
        queue_id = queue_item["id"]

        log.info("crawling", url=url, depth=depth, progress=f"{crawled + 1}/{max_pages}")

        page = crawler.crawl(url)
        if page is None:
            db.mark_queue_failed(queue_id, "crawl_failed")
            continue

        if page.status_code != 200:
            db.mark_queue_failed(queue_id, f"status_{page.status_code}")
            continue

        page_id = db.upsert_page(
            source_id=source_id,
            url=page.url,
            title=page.title,
            content=page.content,
            excerpt=page.excerpt,
        )

        link_data = [(link.url, link.anchor_text) for link in page.links[:100]]
        links_stored = db.store_links(page_id, link_data, page.url)
        log.debug("links_stored", count=links_stored, page_id=page_id)

        if depth < max_depth:
            for link in page.links[:50]:
                db.add_to_crawl_queue(
                    source_id=source_id,
                    url=link.url,
                    priority=max(0, 50 - depth * 10),
                    depth=depth + 1,
                    discovered_from_page_id=page_id,
                )

        db.mark_queue_completed(queue_id)
        crawled += 1

    resolved = db.resolve_pending_link_targets()
    log.info("links_resolved", count=resolved)

    stats = db.get_queue_stats(source_id)
    log.info("web_complete", crawled=crawled, stats=stats)
    return crawled


def main() -> int:
    parser = argparse.ArgumentParser(description="search engine scraper")
    parser.add_argument("--log-level", default="INFO", help="log level")
    parser.add_argument("--json-logs", action="store_true", help="json log output")

    subparsers = parser.add_subparsers(dest="command", required=True)

    wiki_parser = subparsers.add_parser("wikipedia", help="crawl wikipedia")
    wiki_parser.add_argument(
        "--categories",
        nargs="+",
        default=[
            # programming languages
            "Programming_languages",
            "Systems_programming_languages",
            "Scripting_languages",
            "Object-oriented_programming_languages",
            "Functional_languages",
            "Concurrent_programming_languages",
            "Dynamically_typed_programming_languages",
            "Statically_typed_programming_languages",
            "Assembly_languages",
            "Educational_programming_languages",
            "Procedural_programming_languages",
            "Multi-paradigm_programming_languages",
            "C_programming_language_family",
            "Lisp_programming_language_family",
            "ML_programming_language_family",
            "Rust_(programming_language)",
            "Go_(programming_language)",
            "Python_(programming_language)",
            "JavaScript",
            # computer science
            "Data_structures",
            "Algorithms",
            "Machine_learning",
            "Artificial_intelligence",
            "Cryptography",
            "Computer_networking",
            "Operating_systems",
            "Databases",
            # science
            "Physics",
            "Chemistry",
            "Biology",
            "Mathematics",
            "Astronomy",
            # technology
            "Internet",
            "World_Wide_Web",
            "Cloud_computing",
            "Semiconductors",
            # history & culture
            "Ancient_history",
            "World_War_II",
            "Philosophy",
            "Economics",
        ],
        help="seed categories",
    )
    wiki_parser.add_argument("--max-articles", type=int, default=100, help="max articles to crawl")
    wiki_parser.add_argument("--language", default="en", help="wikipedia language")

    web_parser = subparsers.add_parser("web", help="crawl web")
    web_parser.add_argument("--urls", nargs="+", required=True, help="seed urls")
    web_parser.add_argument("--max-pages", type=int, default=100, help="max pages to crawl")
    web_parser.add_argument("--max-depth", type=int, default=2, help="max link depth")
    web_parser.add_argument("--allowed-domains", nargs="+", help="restrict to these domains")

    args = parser.parse_args()

    setup_logging(level=args.log_level, json_output=args.json_logs)

    settings = get_settings()

    try:
        with Database(settings.db) as db:
            if args.command == "wikipedia":
                wiki_settings = settings.wikipedia
                wiki_settings.language = args.language
                with WikipediaClient(settings=wiki_settings) as client:
                    crawl_wikipedia(db, client, args.categories, args.max_articles)

            elif args.command == "web":
                with WebCrawler(
                    settings=settings.crawler,
                    allowed_domains=args.allowed_domains,
                ) as crawler:
                    crawl_web(db, crawler, args.urls, args.max_pages, args.max_depth)

    except KeyboardInterrupt:
        log.info("interrupted")
        return 1
    except Exception as e:
        log.exception("fatal_error", error=str(e))
        return 1

    return 0


if __name__ == "__main__":
    sys.exit(main())
