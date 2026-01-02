import { forwardRef } from "react";
import { MagnifyingGlassIcon, SpinnerGapIcon } from "@phosphor-icons/react";

interface SearchInputProps {
  value: string;
  onChange: (value: string) => void;
  isLoading: boolean;
}

export const SearchInput = forwardRef<HTMLInputElement, SearchInputProps>(
  function SearchInput({ value, onChange, isLoading }, ref) {
    return (
      <div className="relative">
        <input
          ref={ref}
          type="text"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          placeholder="search"
          className="h-12 w-full border-b-2 border-border bg-transparent px-0 text-lg font-light text-text-primary placeholder-text-muted outline-none transition-colors duration-300 focus:border-text-primary"
        />
        <div className="absolute right-0 top-1/2 -translate-y-1/2">
          {isLoading ? (
            <SpinnerGapIcon className="animate-spin text-accent" size={16} />
          ) : (
            <MagnifyingGlassIcon className="text-text-muted" size={16} />
          )}
        </div>
      </div>
    );
  }
);
