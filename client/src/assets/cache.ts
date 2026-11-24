// A per-key cache of async loads (plan render-performance D6): each key loads
// once and shares its promise; a failed load is forgotten so the next call
// retries (a cached rejection would keep a model missing for good). Pure.

/** `load` wrapped so each key loads once while it succeeds. */
export function cached<K, T>(load: (key: K) => Promise<T>): (key: K) => Promise<T> {
  const cache = new Map<K, Promise<T>>();
  return (key) => {
    let p = cache.get(key);
    if (!p) {
      p = load(key);
      cache.set(key, p);
      p.catch(() => {
        if (cache.get(key) === p) cache.delete(key);
      });
    }
    return p;
  };
}
