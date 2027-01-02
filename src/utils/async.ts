/** Async primitives: debounce, TTL cache, request dedup. No DOM. */

export function debounce<T extends (...args: unknown[]) => unknown>(fn: T, ms: number): T {
  let timer: ReturnType<typeof setTimeout>;
  return ((...args: unknown[]) => {
    clearTimeout(timer);
    timer = setTimeout(() => fn(...args), ms);
  }) as unknown as T;
}

export interface TtlCache<T = unknown> {
  get(key: string): T | null;
  set(key: string, data: T): void;
  delete(key: string): void;
  clear(): void;
}

/** Isolated TTL cache (injectable clock for tests). */
export function createTtlCache<T = unknown>(ttlMs: number, now: () => number = Date.now): TtlCache<T> {
  const store = new Map<string, { data: T; ts: number }>();
  return {
    get(key: string): T | null {
      const entry = store.get(key);
      if (!entry) return null;
      if (now() - entry.ts > ttlMs) {
        store.delete(key);
        return null;
      }
      return entry.data;
    },
    set(key: string, data: T): void {
      store.set(key, { data, ts: now() });
    },
    delete(key: string): void {
      store.delete(key);
    },
    clear(): void {
      store.clear();
    },
  };
}

/** Dedup concurrent calls under the same key (each factory has its own map). */
export function createDedup() {
  const pending = new Map<string, Promise<unknown>>();
  return async function deduped<T>(key: string, fn: () => Promise<T>): Promise<T> {
    const existing = pending.get(key);
    if (existing) return existing as Promise<T>;
    const p = fn().finally(() => pending.delete(key));
    pending.set(key, p);
    return p;
  };
}
