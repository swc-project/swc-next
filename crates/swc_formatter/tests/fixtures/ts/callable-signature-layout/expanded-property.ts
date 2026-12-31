type Handler = { run: (event?: Event) => {
  ok: true;
} | { error: Error } };
