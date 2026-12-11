const key: unique symbol = Symbol();
export class C {
  private [key]!: number;
}
