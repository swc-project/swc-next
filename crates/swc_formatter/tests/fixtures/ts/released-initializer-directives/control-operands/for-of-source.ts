declare function read(key: number): number;
for (const value of // @ts-ignore
  (
    read("bad")
  )
) {}
