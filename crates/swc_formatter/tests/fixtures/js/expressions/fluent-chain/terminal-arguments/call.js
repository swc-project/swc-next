const result = client.get(url).pipe(retry({
  times: 3,
}));
