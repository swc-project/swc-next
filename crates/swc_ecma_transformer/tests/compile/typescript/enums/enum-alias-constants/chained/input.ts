namespace N {
  export const x = 42;
  export import y = N.x;
  export import z = N.y;
}
enum E {
  A = N.z,
  B,
}
