declare function read(size: number): number;
async function visit() {
  for await (const item of (// @ts-ignore
  read("one"))) {}
}
