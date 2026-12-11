enum E {
  A = 1,
  B = (({ A } = { A: 2 }), A),
}
