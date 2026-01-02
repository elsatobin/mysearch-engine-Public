import { useEffect } from "react";
import { useAtom, useAtomValue } from "jotai";
import { useQuery } from "@tanstack/react-query";
import { searchQueryAtom, debouncedQueryAtom } from "#/public/store/atoms";
import { fetchSearch } from "#/public/lib/api";

const DEBOUNCE_MS = 150;

export function useSearch() {
  const [query, setQuery] = useAtom(searchQueryAtom);
  const [debouncedQuery, setDebouncedQuery] = useAtom(debouncedQueryAtom);

  useEffect(() => {
    const handler = setTimeout(() => {
      setDebouncedQuery(query);
    }, DEBOUNCE_MS);

    return () => clearTimeout(handler);
  }, [query, setDebouncedQuery]);

  const searchResult = useQuery({
    queryKey: ["search", debouncedQuery],
    queryFn: async () => {
      const result = await fetchSearch(debouncedQuery);
      if (result.isErr()) {
        throw new Error(result.error.message);
      }
      return result.value;
    },
    enabled: debouncedQuery.trim() !== "",
    staleTime: 10000,
  });

  const hasSearched = debouncedQuery.trim() !== "";
  const results = searchResult.data?.results ?? [];
  const searchTimeUs = searchResult.data?.searchTimeUs ?? null;
  const wasCached = searchResult.data?.wasCached ?? null;

  return {
    query,
    setQuery,
    hasSearched,
    results,
    searchTimeUs,
    wasCached,
    isLoading: searchResult.isFetching,
    error: searchResult.error,
  };
}

export function useSearchQuery() {
  return useAtomValue(searchQueryAtom);
}
