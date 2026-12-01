const flags = [
    !(items.some((item) => {
        return item.enabled;
    }) &&
        // eslint-disable-next-line no-undef
        missing),
];
