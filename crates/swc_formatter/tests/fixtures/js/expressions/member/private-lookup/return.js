class Cache {
  #record = 1;
  value(anotherCacheInstance) {
    return anotherCacheInstance.#record;
  }
}
