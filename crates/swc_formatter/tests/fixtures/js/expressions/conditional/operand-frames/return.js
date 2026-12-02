function pick() {
  return ready ? primaryCandidate + secondaryCandidate : fallback;
}
