// eslint-disable-next-line no-undef
fetchData().then((r) => { use(r); }).then(transform).catch(handleError);
