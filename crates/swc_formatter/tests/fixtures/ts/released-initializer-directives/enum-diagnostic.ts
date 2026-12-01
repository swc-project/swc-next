declare function read(key: number): string;
const bad = "bad";
enum Entry {
  Inner = (// @ts-ignore
    read(bad)),
  Outer = // @ts-expect-error
    (read(bad)),
}
