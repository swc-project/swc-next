switch (x) {
  case 0:
    /* c8 ignore next 2 */
    // prettier-ignore
    ;[a,   b].forEach(f)
    break;
  default:
    /* c8 ignore next 2 */
    // prettier-ignore
    (a ||   b).run()
    done()
}
