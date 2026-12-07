function f(console) {
  console.log(1);
}
with (o) console.log(2);
console.a.b(3);
console.log.bind(console);
console?.log(4).a;
console?.log(5).a?.b;
