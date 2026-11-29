declare function read(size: number): number;
for (const key in (// @ts-ignore
read("one"))) {}
