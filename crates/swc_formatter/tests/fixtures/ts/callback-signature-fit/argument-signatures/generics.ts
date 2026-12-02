schedule(<T extends Item>(item: T) => { use(item); }, 500);
listen(event, <T = Item>(item: T) => { use(item); });
listen(event, function <T extends Item>(item: T) { use(item); });
listen(event, <T extends VeryLongConstraintNumberOne | VeryLongConstraintNumberTwo>(item: T) => { use(item); });
