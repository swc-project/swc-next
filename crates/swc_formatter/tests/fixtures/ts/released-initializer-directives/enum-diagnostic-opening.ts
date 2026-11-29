declare function read(key: number): string;
const bad = "bad";
enum Entry {
  Item = // @ts-expect-error
    (
      read(bad)
    ),
}
