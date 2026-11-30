declare function read(key: number): number;
for (const value in // @ts-ignore
  (
    read("bad")
  )
) {}
