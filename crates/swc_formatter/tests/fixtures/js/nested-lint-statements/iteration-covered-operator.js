// eslint-disable-next-line no-restricted-syntax
for (const x of 
  items
) {
  work(x);
}

// eslint-disable-next-line no-restricted-syntax
for (const item of
  // Eligibility depends on the environment
  getItems(aaa, bbb)) {
  work(item);
}
