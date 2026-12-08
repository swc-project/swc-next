import { Dep, UnusedT } from "./dep";
import { PropType } from "./prop";
import { RetType } from "./ret";
import * as ns from "./ns";

declare function Dec(): any;

@Dec()
export class Service<UnusedT> {
  @Dec()
  prop!: PropType;

  constructor(dep: Dep, t: UnusedT, sub: ns.Sub) {}

  @Dec()
  method(dep: Dep): RetType {
    return {} as RetType;
  }

  @Dec()
  get value(): RetType {
    return {} as RetType;
  }
}

export function create() {
  const Dep = 1;
  @Dec()
  class Inner {
    constructor(dep: Dep) {}
  }
  return [Dep, Inner];
}
