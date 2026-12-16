let hasOwn = Object.hasOwn;
if (!hasOwn) hasOwn = Function.call.bind(Object.prototype.hasOwnProperty);
export const state = { _ready: true, _pending: false };
export const ready = hasOwn(state, "_ready");
const has = Object.hasOwn || ((object, key) => Object.prototype.hasOwnProperty.call(object, key));
export const options = { _debug: true };
export const debug = has(options, "_debug");
export const pending = state._pending;
let hasKey;
hasKey = Object.hasOwn;
if (!hasKey) hasKey = Function.call.bind(Object.prototype.hasOwnProperty);
export const data = { _loaded: true };
export const loaded = hasKey(data, "_loaded");
export const flags = { _enabled: true };
const hasFlag = Object.hasOwn ? Object.hasOwn.bind(null, flags) : Object.prototype.hasOwnProperty.bind(flags);
export const enabled = hasFlag("_enabled");
export const limits = { _max: 1, _min: 0 };
const hasLimit = Object.hasOwn ? Reflect.has : Reflect.has.bind(null, limits);
export const limited = Object.hasOwn ? hasLimit(limits, "_max") : hasLimit("_min");
export const bounds = { _low: 0, _high: 1 };
const hasBound = Object.hasOwn ? Reflect.has : Reflect.has.bind(null, bounds);
const checkBound = hasBound;
export const bounded = Object.hasOwn ? checkBound(bounds, "_high") : checkBound("_low");
export const entries = { _entry: 1, _item: 2 };
function hasEntry() {
  const check = Object.hasOwn ? Reflect.has : hasEntryBound;
  return Object.hasOwn ? check(entries, "_item") : check("_entry");
}
const hasEntryBound = Reflect.has.bind(null, entries);
export const entry = hasEntry();
export const settings = { _theme: 1 };
const { hasOwn: hasSetting = (object, key) => Object.prototype.hasOwnProperty.call(object, key) } = Object;
export const themed = hasSetting(settings, "_theme");
export const caches = { _cached: 1 };
function hasCache() {
  const { hasOwn = (object, key) => Object.prototype.hasOwnProperty.call(object, key) } = Object;
  return hasOwn(caches, "_cached");
}
export const cached = hasCache();
export const items = { _stock: 1 };
const { hasOwn: hasItem } = Object;
export const stocked = (hasItem || (() => false))(items, "_stock");
export const rows = { _row: 1 };
export const hasRow = (Object.hasOwn || ((object, key) => Object.prototype.hasOwnProperty.call(object, key)))(rows, "_row");
export const users = { _admin: true };
export const admin = (Object.hasOwn ? Object.hasOwn.bind(null, users) : Reflect.has.bind(null, users))("_admin");
export const groups = { _staff: true };
const hasGroup = Reflect.has.bind(null, groups);
export const staff = (!Object.hasOwn ? hasGroup : Reflect.has)(groups, "_staff");
