var _appVersion = 42;
class Host extends require("./base.cjs").Base {
  current() { return super._baseMethod() + this._baseField; }
  static make() { return super._create(); }
  _own() { return function () { return this._plain; }; }
}
class Local { _own() { return this._value; } }
console.log(this._appVersion, new Host().current(), Host.make(), new Local()._own());
console.log({ _baseMethod: 1, _baseField: 2, _create: 3, _value: 4, _plain: 5 });
class Bus extends require("node:events") {}
class Channel extends Bus { count() { return this.listenerCount("data"); } }
console.log(new Bus().listenerCount("data"), new Channel().count(), { listenerCount: 6 });
var WidgetBase = class {};
class Widget extends this.WidgetBase {}
console.log(new Widget() instanceof WidgetBase);
var _methodName = "run";
class Service { [this._methodName]() { return 7; } }
console.log(new Service().run());
