function setup() {
  if (process.env.NODE_ENV !== "production" && !window.__REDUX_DEVTOOLS_EXTENSION__) { // eslint-disable-line no-undef
    enable();
  }
}
