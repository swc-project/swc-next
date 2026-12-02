class Cache {
  #record = 1;
  copy(anotherCacheInstance) {
    this.record = anotherCacheInstance.#record;
  }
}
