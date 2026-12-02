class Cache {
  #cachedRecordValue?: number;
  value(other: Cache) {
    return other.#cachedRecordValue!;
  }
}
