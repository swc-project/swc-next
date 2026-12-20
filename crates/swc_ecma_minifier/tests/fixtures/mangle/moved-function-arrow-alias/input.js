function attach() {
  const render = () => this.render();
  listen(function () {
    const handler = render;
    handler();
  });
}
