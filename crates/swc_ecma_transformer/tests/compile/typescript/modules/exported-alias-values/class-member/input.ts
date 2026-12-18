class C {
  static x = 1;
}
namespace C {
  export interface x {}
}
export import A = C.x;
