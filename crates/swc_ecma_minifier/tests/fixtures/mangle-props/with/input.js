var obj = { readProperty: 1, writtenProperty: 2, declaredProperty: 3, renamedProperty: 4 };
with (obj) {
  console.log(readProperty);
  (function () { writtenProperty = 5; })();
  var declaredProperty = 6;
}
console.log(obj.writtenProperty, obj.declaredProperty, obj.renamedProperty);
