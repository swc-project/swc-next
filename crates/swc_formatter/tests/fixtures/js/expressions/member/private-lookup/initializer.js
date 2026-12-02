class Cache {
  #record = 1;
  value(anotherCacheInstance) {
    const value = anotherCacheInstance.#record;
  }
}
