listen(({ longPropertyName: name }) => { use(name); }, event);
listen(event, ({ longPropertyName: name }) => { use(name); });
listen(event, ({ muchLongerPropertyNameThatDoesNotFit: muchLongerLocalNameThatDoesNotFit }) => { use(); });
