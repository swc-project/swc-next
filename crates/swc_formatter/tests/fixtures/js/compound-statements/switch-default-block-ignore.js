switch (x) {default: // prettier-ignore
{f( 1 );}}

switch (value) {
  case 1: /* prettier-ignore */ {
    run( 1 );
  }
  case test( 2 ) /* prettier-ignore */: {
    run( 2 );
  }
  case test( 3 ): // prettier-ignore
  {
    run( 3 );
  }
  case 4:
    // prettier-ignore
  {
    run( 4 );
  }
  case 5:
  // prettier-ignore
    {
      run( 5 );
    }
  case 6: /* load
   * from cache */ /* prettier-ignore */ {
    run( 6 );
  }
  default: /* prettier-ignore */ {
    stop( 7 );
  }
}
