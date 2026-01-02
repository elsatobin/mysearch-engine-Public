import { useEffect, useRef } from "react";
import { useSearch } from "#/public/hooks/useSearch";
import { useStats } from "#/public/hooks/useStats";
import { SearchInput } from "#/public/components/SearchInput";
import { SearchResultCard } from "#/public/components/SearchResultCard";
import { StatsBar } from "#/public/components/StatsBar";
import { EmptyState } from "#/public/components/EmptyState";

export function App() {
  const inputRef = useRef<HTMLInputElement>(null);
  const statsQuery = useStats();
  const {
    query,
    setQuery,
    hasSearched,
    results,
    searchTimeUs,
    wasCached,
    isLoading,
  } = useSearch();

  useEffect(() => {
    const handleKeydown = (e: KeyboardEvent) => {
      if (e.key === "/" && document.activeElement !== inputRef.current) {
        e.preventDefault();
        if (inputRef.current !== null) {
          inputRef.current.focus();
        }
      }
      if (e.key === "Escape" && inputRef.current !== null) {
        inputRef.current.blur();
      }
    };

    window.addEventListener("keydown", handleKeydown);
    return () => window.removeEventListener("keydown", handleKeydown);
  }, []);

  useEffect(() => {
    if (inputRef.current !== null) {
      inputRef.current.focus();
    }
  }, []);

  return (
    <div className="mx-auto min-h-screen max-w-xl px-6 py-16">
      <header className="mb-16">
        <SearchInput
          ref={inputRef}
          value={query}
          onChange={setQuery}
          isLoading={isLoading}
        />
      </header>

      <div className="mb-8">
        <StatsBar
          stats={statsQuery.data}
          searchTimeUs={hasSearched ? searchTimeUs : null}
          wasCached={hasSearched ? wasCached : null}
          resultCount={hasSearched ? results.length : null}
        />
      </div>

      {hasSearched && results.length === 0 && !isLoading && (
        <EmptyState type="no-results" query={query} />
      )}

      {!hasSearched && <EmptyState type="initial" />}

      <div className="divide-y divide-(--color-border-subtle)">
        {results.map((result, index) => (
          <SearchResultCard
            key={result.pageId}
            result={result}
            index={index}
          />
        ))}
      </div>

      <style>{`
        @keyframes fadeIn {
          from { opacity: 0; }
          to { opacity: 1; }
        }
      `}</style>
    </div>
  );
}
