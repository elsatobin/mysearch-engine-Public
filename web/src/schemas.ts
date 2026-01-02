import { z } from "zod";

export const SearchResultSchema = z.object({
  pageId: z.coerce.number(),
  title: z.string(),
  score: z.coerce.number(),
  url: z.string().nullable(),
});

export const SearchDataSchema = z.object({
  results: z.array(SearchResultSchema),
  searchTimeUs: z.coerce.number(),
  wasCached: z.coerce.boolean(),
});

export const StatsSchema = z.object({
  loaded: z.coerce.boolean(),
  termsCount: z.coerce.number(),
  docsCount: z.coerce.number(),
  totalPostings: z.coerce.number(),
});

export const ApiErrorSchema = z.object({
  code: z.string(),
  message: z.string(),
});

export const ApiEnvelopeSchema = <T extends z.ZodTypeAny>(dataSchema: T) =>
  z.discriminatedUnion("ok", [
    z.object({ ok: z.literal(true), data: dataSchema }),
    z.object({ ok: z.literal(false), error: ApiErrorSchema }),
  ]);

export const SearchResponseSchema = ApiEnvelopeSchema(SearchDataSchema);
export const StatsResponseSchema = ApiEnvelopeSchema(StatsSchema);

export type SearchResult = z.infer<typeof SearchResultSchema>;
export type SearchData = z.infer<typeof SearchDataSchema>;
export type Stats = z.infer<typeof StatsSchema>;
export type ApiError = z.infer<typeof ApiErrorSchema>;
export type SearchResponse = z.infer<typeof SearchResponseSchema>;
export type StatsResponse = z.infer<typeof StatsResponseSchema>;
