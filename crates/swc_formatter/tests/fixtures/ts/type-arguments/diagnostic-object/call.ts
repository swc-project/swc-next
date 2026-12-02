function f() {
  // @ts-ignore
  foo<{
    a: 1;
  }>();
}
