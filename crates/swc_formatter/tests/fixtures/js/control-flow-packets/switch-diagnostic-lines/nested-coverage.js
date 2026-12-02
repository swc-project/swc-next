function render(kind) {
switch (kind) {
  case "a": {
    const   x = compute( a,  1 );
    if (x) {
      /* c8 ignore next */
      throw   new Error( "bad" );
    }
    return x;
  }
}
}
