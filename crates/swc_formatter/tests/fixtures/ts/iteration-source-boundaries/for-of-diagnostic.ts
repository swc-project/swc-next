declare function read(size: number): number;
for (const item of (// @ts-expect-error
read("one"))) {}
