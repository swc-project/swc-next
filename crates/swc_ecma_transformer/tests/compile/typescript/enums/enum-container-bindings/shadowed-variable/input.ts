enum E {
  A = 1,
  B = (() => {
    const E = { A: 42 };
    return A;
  })(),
}
