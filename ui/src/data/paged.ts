// I1.3b: cursor-paged queries: a page at a time, each from the cursor the last page gave, never
// skipping or repeating a row (the server's cursors are keysets).
import { useInfiniteQuery, type QueryKey } from "@tanstack/react-query";

export interface Page<T> {
  items: T[];
  next: string | null;
}

/** A paged query: its rows so far, flattened; `more` loads the next page. */
export function usePaged<T>(key: QueryKey, fetchPage: (cursor: string | null) => Promise<Page<T>>, enabled = true) {
  const q = useInfiniteQuery({
    queryKey: key,
    queryFn: ({ pageParam }) => fetchPage(pageParam),
    initialPageParam: null as string | null,
    getNextPageParam: (last) => last.next,
    enabled,
  });
  const items = q.data?.pages.flatMap((p) => p.items) ?? [];
  return { ...q, items, more: () => (q.hasNextPage && !q.isFetchingNextPage ? void q.fetchNextPage() : undefined) };
}
