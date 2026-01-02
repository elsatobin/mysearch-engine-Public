interface EmptyStateProps {
  type: "no-results" | "initial";
  query?: string;
}

export function EmptyState({ type, query }: EmptyStateProps) {
  if (type === "no-results") {
    return (
      <div className="py-20 text-center">
        <p className="font-(--font-serif) text-sm text-text-muted">
          no results for "{query}"
        </p>
      </div>
    );
  }

  return null;
}
