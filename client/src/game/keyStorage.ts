// One localStorage/sessionStorage key, surviving blocked or missing storage
// (plan accounts D15: shared by the menu, settings, rejoin and login cache).

/** Get/set one key; `store` is resolved lazily so a blocked global degrades instead of crashing. */
export function keyStorage(store: () => Storage, key: string) {
  return {
    get: (): string | null => {
      try {
        return store().getItem(key);
      } catch {
        return null;
      }
    },
    set: (value: string | null): void => {
      try {
        if (value === null) store().removeItem(key);
        else store().setItem(key, value);
      } catch {
        // Storage unavailable: the value lasts for this visit only.
      }
    },
  };
}
