function report(value) {
    switch(value) {
        case 'ready': clean( 'ready' ); break;
        default:
            // eslint-disable-next-line no-undef
            fallback(  2 );
            finish(  3  );
    }
}
