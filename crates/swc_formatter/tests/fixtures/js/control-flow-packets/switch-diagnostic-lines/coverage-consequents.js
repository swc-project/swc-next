switch (x) {
  case 0:
    /* c8 ignore next 2 */
    work(first, second, third);
    finish();
  default:
    recover(first,second,third);
}
