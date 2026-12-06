/**
 * Requests each id at most once (pending or done). A failed request may be retried;
 * forget(id) allows a fresh request (e.g. playtime changed after a game ended).
 */
export function createRequester<T>(fetch: (id: string) => Promise<T>, store: (id: string, value: T) => void) {
  const requested = new Set<string>();
  return {
    request(id: string): Promise<void> {
      if (requested.has(id)) return Promise.resolve();
      requested.add(id);
      return fetch(id).then(
        (v) => store(id, v),
        () => void requested.delete(id),
      );
    },
    has: (id: string) => requested.has(id),
    forget: (id: string) => void requested.delete(id),
  };
}
