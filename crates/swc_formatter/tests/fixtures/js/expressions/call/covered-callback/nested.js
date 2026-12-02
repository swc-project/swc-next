function create() {
    // eslint-disable-next-line no-undef
    return new Promise((resolve, reject) => dispatch(this, 'ready', function* () {
        // eslint-disable-next-line no-console
        console.log('working')
        resolve()
    }));
}
