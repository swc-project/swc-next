const holder = {};
holder.ns = await import("./dep.js");
export const assigned = holder.ns.exportedName;
const literal = { ns: await import("./dep.js") };
export const initialized = literal.ns.literalName;
export const local = { localOnly: 1 };
console.log(local.localOnly);
let later;
later = { ns: await import("./dep.js") };
export const reassigned = later.ns.laterName;
export class Loader {
  async load() {
    this.ns = await import("./dep.js");
    return this.ns.loadedName;
  }
}
export class Field {
  ns = import.meta.fieldModule;
  read() {
    return this.ns.fieldName;
  }
}
export class PrivateField {
  #ns = import.meta.privateModule;
  read() {
    return this.#ns.privateFieldName;
  }
}
export class PrivateLoader {
  #ns;
  async load() {
    this.#ns = await import("./dep.js");
    return this.#ns.privateLoadedName;
  }
}
export class PrivateStatic {
  static #ns = require("./dep.js");
  static read() {
    return PrivateStatic.#ns.privateStaticName;
  }
}
export class PrivateOther {
  #ns = require("./dep.js");
  same(other) {
    return other.#ns.privateOtherName;
  }
}
export class PrivateOuter {
  static #ns = require("./dep.js");
  static Inner = class {
    read() {
      return PrivateOuter.#ns.outerPrivateName;
    }
  };
}
const early = {};
const earlyAlias = early;
early.ns = await import("./dep.js");
export const beforeStore = earlyAlias.ns.earlyName;
const late = {};
late.ns = await import("./dep.js");
const lateAlias = late;
export const afterStore = lateAlias.ns.lateName;
const assignedHolder = {};
let assignedAlias;
assignedAlias = assignedHolder;
assignedAlias.ns = await import("./dep.js");
export const throughAlias = assignedHolder.ns.assignedAliasName;
const staticModule = await import("./dep.js");
export class StaticField {
  static ns = staticModule;
}
export const throughClass = StaticField.ns.staticName;
const ExpressionField = class {
  static ns = import.meta.expressionModule;
};
export const throughExpression = ExpressionField.ns.expressionName;
const destructured = { ns: await import("./dep.js") };
const { ns } = destructured;
export const fromPattern = ns.patternName;
const renamed = { ns: await import("./dep.js") };
const { ns: alias } = renamed;
export const fromAlias = alias.aliasName;
export const fromHolder = renamed.ns.holderName;
const nested = { ns: await import("./dep.js") };
const {
  ns: { nestedName },
} = nested;
export const fromNested = nestedName;
export const fromNestedHolder = nested.ns.nestedHolderName;
const pattern = {};
pattern.ns = await import("./dep.js");
let assignedNs;
({ ns: assignedNs } = pattern);
export const fromAssignedPattern = assignedNs.assignedPatternName;
class Service {
  constructor() {
    this.ns = require("./dep.js");
  }
}
class DerivedService extends Service {
  read() {
    return this.ns.inheritedName;
  }
}
export const fromSubclass = new DerivedService().read();
export const fromInstance = new Service().ns.instanceName;
const service = new Service();
export const fromInstanceBinding = service.ns.instanceBindingName;
class DerivedStatic extends StaticField {}
export const fromStaticSubclass = DerivedStatic.ns.inheritedStaticName;
const { ns: created } = new Field();
export const fromNew = created.newPatternName;
const deep = { state: { ns: await import("./dep.js") } };
export const fromDeep = deep.state.ns.deepName;
const { state: { ns: deepNs } } = deep;
export const fromDeepPattern = deepNs.deepPatternName;
const { ns: stateNs } = deep.state;
export const fromState = stateNs.stateName;
const deepAssigned = { state: {} };
deepAssigned.state.ns = await import("./dep.js");
const deepAlias = deepAssigned;
export const fromDeepAssigned = deepAlias.state.ns.deepAssignedName;
const outer = { state: { ns: await import("./dep.js") } };
const outerState = outer.state;
export const fromStateCopy = outerState.ns.stateCopyName;
const storedState = {};
storedState.state = {};
storedState.state.ns = await import("./dep.js");
let laterState;
laterState = storedState.state;
export const fromAssignedState = laterState.ns.assignedStateName;
const inside = { ns: await import("./dep.js") };
const wrapper = { inside };
export const fromShorthand = wrapper.inside.ns.shorthandName;
const keyed = { held: inside };
export const fromKeyed = keyed.held.ns.keyedName;
const spreadBase = { ns: await import("./dep.js") };
const spreadCopy = { ...spreadBase };
export const fromSpread = spreadCopy.ns.spreadName;
export const fromSpreadBase = spreadBase.ns.spreadBaseName;
export const loader = {
  async load() {
    this.ns = await import("./dep.js");
  },
  read() {
    return this.ns.objectMethodName;
  },
};
const listed = { list: { ns: await import("./dep.js") } };
const { list } = listed;
export const fromListPattern = list.ns.listPatternName;
let assignedList;
({ list: assignedList } = listed);
export const fromAssignedList = assignedList.ns.assignedListName;
const original = { ns: await import("./dep.js") };
let active = original;
if (globalThis.reset) active = {};
export const fromReassignedCopy = active.ns.reassignedCopyName;
const chosen = globalThis.window ? { ns: null } : { ns: await import("./dep.js") };
export const fromConditional = chosen.ns.conditionalName;
const preset = globalThis.window ? {} : null;
const fallback = preset || { ns: await import("./dep.js") };
export const fromFallback = fallback.ns.fallbackName;
const nullish = preset ?? { ns: await import("./dep.js") };
export const fromNullish = nullish.ns.nullishName;
function Client() {
  this.ns = require("./dep.js");
}
Client.prototype.read = function () {
  return this.ns.prototypeMethodName;
};
export const fromConstructor = new Client().read();
function Legacy() {
  this.ns = require("./dep.js");
}
Legacy.prototype = {
  read() {
    return this.ns.prototypeObjectName;
  },
};
export const fromPrototypeObject = new Legacy().read();
