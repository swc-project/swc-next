namespace N {
  export namespace API {
    export declare function read(): number;
  }
  const [value = API] = [];
  console.log(typeof value);
}
