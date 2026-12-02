const result = x.cc(({ a }) => (b) => {}).props(1);
const values = [read(({ a }) => (b) => {}), 1];
const other = [read(({ a }) => (b) => { use(a, b); }), 1];
