function f(ready) {
  if (ready
    // eslint-disable-next-line no-undef -- test and body share this line
    || missingTest) missingBody();
}
