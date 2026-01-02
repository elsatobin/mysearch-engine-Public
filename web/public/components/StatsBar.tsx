import type { Stats } from "#/src/schemas";

interface StatsBarProps {
  stats: Stats | null | undefined;
  searchTimeUs: number | null;
  wasCached: boolean | null;
  resultCount: number | null;
}

function formatTime(us: number): string {
  if (us < 1000) {
    return `${us}µs`;
  }
  return `${(us / 1000).toFixed(2)}ms`;
}

export function StatsBar({
  stats,
  searchTimeUs,
  wasCached,
  resultCount,
}: StatsBarProps) {
  const hasStats = stats !== null && stats !== undefined;

  return (
    <div className="flex flex-wrap items-center gap-x-8 gap-y-2 font-mono text-[10px] uppercase tracking-[0.2em] text-text-muted">
      {hasStats && (
        <>
          <span>{stats.docsCount.toLocaleString()} docs</span>
          <span>{stats.termsCount.toLocaleString()} terms</span>
        </>
      )}
      {searchTimeUs !== null && (
        <>
          <span className="text-text-secondary">
            {formatTime(searchTimeUs)}
          </span>
          {wasCached === true && (
            <span className="text-accent">cached</span>
          )}
        </>
      )}
      {resultCount !== null && (
        <span>
          <span className="text-accent">{resultCount}</span> found
        </span>
      )}
    </div>
  );
}
