switch (value) {
  case 0: clean( 1 ); break;
  default: {
    // eslint-disable-next-line no-undef
    fallback(  2 );
    finish(  3  );
  }
}
