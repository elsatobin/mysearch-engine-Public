import type { SearchResult } from "#/src/schemas";

interface SearchResultCardProps {
  result: SearchResult;
  index: number;
}

function formatDomain(url: string | null): string | null {
  if (url === null) return null;
  try {
    const parsed = new URL(url);
    return parsed.hostname.replace(/^www\./, "");
  } catch {
    return null;
  }
}

export function SearchResultCard({ result, index }: SearchResultCardProps) {
  const domain = formatDomain(result.url);

  return (
    <a
      href={result.url ?? "#"}
      target="_blank"
      rel="noopener noreferrer"
      className="group block border-b border-border-subtle py-5 transition-colors duration-200 last:border-b-0 hover:bg-bg-hover"
      style={{
        animationDelay: `${index * 30}ms`,
        animation: "fadeIn 0.3s ease-out forwards",
        opacity: 0,
      }}
    >
      <div className="flex items-baseline justify-between gap-6">
        <div className="min-w-0 flex-1">
          <h3 className="mb-1 truncate font-(--font-serif) text-base text-text-primary transition-colors group-hover:text-accent">
            {result.title}
          </h3>
          {domain !== null && (
            <p className="truncate text-xs tracking-wider text-text-muted">
              {domain}
            </p>
          )}
        </div>
        <span className="shrink-0 font-mono text-[10px] tracking-widest text-text-muted">
          {result.score.toFixed(2)}
        </span>
      </div>
    </a>
  );
}
