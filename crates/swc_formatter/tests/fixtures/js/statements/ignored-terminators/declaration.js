function next(items) {
  // prettier-ignore
  let   item = items.pop()
  while (item) {
    // prettier-ignore
    if (item.done) break
    item = items.pop()
  }
}
