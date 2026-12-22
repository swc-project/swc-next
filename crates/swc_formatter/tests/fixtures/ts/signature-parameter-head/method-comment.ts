type Cache = {
  provide<T>( // Load from the cache or compute a new entry.
    key: string,
    callback: (value: T) => void,
  ): void;
};
