// A decorator written as a property reference receives its original base.
export function _decorator_receiver(receiver, name) {
  const decorator = receiver[name];
  return (target, context) => Reflect.apply(decorator, receiver, [target, context]);
}
