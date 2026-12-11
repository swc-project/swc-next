const o = {
  get value() {
    return () => useState(0);
  },
};
