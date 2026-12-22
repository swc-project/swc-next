interface Cache {
  put<T> /* value */ ( // Store an entry
    value: T
  ): void;
}
