function C() {}
C.x = 1;
namespace C {
  export interface y {}
}
export import A = C.x;
