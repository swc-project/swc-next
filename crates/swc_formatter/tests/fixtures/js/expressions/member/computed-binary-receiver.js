function find() {
  const value = (firstCandidate || secondCandidate || fallback)[key];
  (firstCandidate || secondCandidate || fallback)[key] = value;
  return (firstIndex + secondIndex + lastIndex)?.[key];
}
