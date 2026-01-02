import { Elysia, t } from "elysia";
import { staticPlugin } from "@elysiajs/static";
import postgres from "postgres";
import { ok, err, Result } from "neverthrow";
import type { SearchData, Stats, ApiError, SearchResponse, StatsResponse } from "./schemas";

const DB_HOST = process.env.DB_HOST ?? "localhost";
const DB_PORT = parseInt(process.env.DB_PORT ?? "28818", 10);
const DB_NAME = process.env.DB_NAME ?? "search_engine";
const DB_USER = process.env.DB_USER ?? process.env.USER ?? "postgres";

const sql = postgres({
  host: DB_HOST,
  port: DB_PORT,
  database: DB_NAME,
  username: DB_USER,
});

interface DbSearchRow {
  page_id: number;
  title: string;
  score: number;
  search_time_us: number;
  was_cached: boolean;
}

interface DbPageRow {
  id: number;
  url: string;
}

interface DbStatsRow {
  loaded: boolean;
  terms_count: number;
  docs_count: number;
  total_postings: number;
}

function success<T>(data: T): { ok: true; data: T } {
  return { ok: true, data };
}

function failure(code: string, message: string): { ok: false; error: ApiError } {
  return { ok: false, error: { code, message } };
}

async function performSearch(
  query: string,
  limit: number
): Promise<Result<SearchData, ApiError>> {
  if (query.trim() === "") {
    return ok({ results: [], searchTimeUs: 0, wasCached: false });
  }

  try {
    const rows = await sql<DbSearchRow[]>`
      SELECT 
        page_id, 
        title, 
        ROUND(score::numeric, 4)::float as score, 
        search_time_us,
        was_cached
      FROM search_mem_timed(${query}, ${limit})
    `;

    if (rows.length === 0) {
      return ok({ results: [], searchTimeUs: 0, wasCached: false });
    }

    const searchTimeUs = rows[0].search_time_us;
    const wasCached = rows[0].was_cached;

    const pageIds = rows.map((r) => r.page_id);
    const pages = await sql<DbPageRow[]>`
      SELECT id, url FROM pages WHERE id = ANY(${pageIds})
    `;
    const urlMap = new Map(pages.map((p) => [p.id, p.url]));

    const results = rows.map((r) => ({
      pageId: r.page_id,
      title: r.title,
      score: r.score,
      url: urlMap.get(r.page_id) ?? null,
    }));

    return ok({ results, searchTimeUs, wasCached });
  } catch (e) {
    const message = e instanceof Error ? e.message : "unknown error";
    return err({ code: "SEARCH_ERROR", message });
  }
}

async function getStats(): Promise<Result<Stats, ApiError>> {
  try {
    const rows = await sql<DbStatsRow[]>`SELECT * FROM search_mem_stats()`;

    if (rows.length === 0) {
      return err({ code: "NO_STATS", message: "no stats available" });
    }

    const row = rows[0];
    return ok({
      loaded: row.loaded,
      termsCount: row.terms_count,
      docsCount: row.docs_count,
      totalPostings: row.total_postings,
    });
  } catch (e) {
    const message = e instanceof Error ? e.message : "unknown error";
    return err({ code: "STATS_ERROR", message });
  }
}

const app = new Elysia()
  .use(
    await staticPlugin({
      prefix: "/",
      assets: "public",
    })
  )
  .get(
    "/api/search",
    async ({ query }): Promise<SearchResponse> => {
      const searchQuery: string = query.q;
      const limit: number = query.limit ?? 10;

      const result = await performSearch(searchQuery, limit);

      return result.match(
        (data) => success(data),
        (error) => failure(error.code, error.message)
      );
    },
    {
      query: t.Object({
        q: t.String(),
        limit: t.Optional(t.Numeric({ default: 10 })),
      }),
    }
  )
  .get("/api/stats", async (): Promise<StatsResponse> => {
    const result = await getStats();

    return result.match(
      (data) => success(data),
      (error) => failure(error.code, error.message)
    );
  })
  .listen(3000);

console.log(`search engine running at http://localhost:${app.server?.port}`);

export type App = typeof app;
