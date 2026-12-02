const attribute = <Foo onChange={({ target }) => (value) => update(target, value)} />;
const child = <Foo>{({ target }) => (value) => update(target, value)}</Foo>;
const flat = <Foo onChange={(a) => (b) => update(a, b)} />;
const hugged = <Foo onChange={({ target }) => (value) => ({ target, value })} />;
