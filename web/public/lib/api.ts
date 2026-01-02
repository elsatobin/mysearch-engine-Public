import { treaty } from "@elysiajs/eden";
import { ok, err, Result } from "neverthrow";
import {
  SearchResponseSchema,
  StatsResponseSchema,
  type SearchData,
  type Stats,
  type ApiError,
} from "#/src/schemas";
import type { App } from "#/src/index";

const client = treaty<App>(window.location.origin);

export async function fetchStats(): Promise<Result<Stats, ApiError>> {
  try {
    const { data, error } = await client.api.stats.get();

    if (error !== null) {
      return err({ code: "NETWORK_ERROR", message: "failed to fetch stats" });
    }

    if (data === null) {
      return err({ code: "NO_DATA", message: "no data returned" });
    }

    const parsed = StatsResponseSchema.safeParse(data);
    if (!parsed.success) {
      return err({ code: "PARSE_ERROR", message: "invalid response format" });
    }

    if (!parsed.data.ok) {
      return err(parsed.data.error);
    }

    return ok(parsed.data.data);
  } catch (e) {
    const message = e instanceof Error ? e.message : "unknown error";
    return err({ code: "UNEXPECTED_ERROR", message });
  }
}

export async function fetchSearch(
  query: string,
  limit: number = 20
): Promise<Result<SearchData, ApiError>> {
  if (query.trim() === "") {
    return ok({ results: [], searchTimeUs: 0, wasCached: false });
  }

  try {
    const { data, error } = await client.api.search.get({
      query: { q: query, limit },
    });

    if (error !== null) {
      return err({ code: "NETWORK_ERROR", message: "search request failed" });
    }

    if (data === null) {
      return err({ code: "NO_DATA", message: "no data returned" });
    }

    const parsed = SearchResponseSchema.safeParse(data);
    if (!parsed.success) {
      return err({ code: "PARSE_ERROR", message: "invalid response format" });
    }

    if (!parsed.data.ok) {
      return err(parsed.data.error);
    }

    return ok(parsed.data.data);
  } catch (e) {
    const message = e instanceof Error ? e.message : "unknown error";
    return err({ code: "UNEXPECTED_ERROR", message });
  }
}
