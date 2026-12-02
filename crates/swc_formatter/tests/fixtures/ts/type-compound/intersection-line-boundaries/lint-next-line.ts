type Two = A & // eslint-disable-next-line no-restricted-syntax
  { x: C };
type Three = A & B & // eslint-disable-next-line no-restricted-syntax
  { y: C };
type Following = { z: C };
