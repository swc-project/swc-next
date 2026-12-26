if (foo.debug) {}
console.log(value.debug);
if (value.debug) {
  console.log("Pass");
}
console.log(value);
console.log(process.env, process.env.NODE_ENV, process.env["NODE_ENV"], import.meta.env.MODE);
