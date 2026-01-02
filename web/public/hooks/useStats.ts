import { useQuery } from "@tanstack/react-query";
import { fetchStats } from "#/public/lib/api";

export function useStats() {
  return useQuery({
    queryKey: ["stats"],
    queryFn: async () => {
      const result = await fetchStats();
      if (result.isErr()) {
        throw new Error(result.error.message);
      }
      return result.value;
    },
    staleTime: 30000,
    retry: 1,
  });
}
