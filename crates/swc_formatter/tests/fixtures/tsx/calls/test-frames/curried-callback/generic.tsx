test("passes through", <T,>(item: T) => (key: keyof T) => <Widget value={item[key]} />);
