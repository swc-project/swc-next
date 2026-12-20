register(function () {
  function* items() { yield load(); }
  listen(function () {
    const getItems = items;
    consume(getItems());
  });
});
