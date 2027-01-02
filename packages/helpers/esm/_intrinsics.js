// Read built-ins in the helper's scope when the input binds the same name.
// Lazy getters let unrelated helpers load before optional globals are installed.
export const _intrinsics = {
  get Array() { return Array; },
  get BigInt() { return BigInt; },
  get Boolean() { return Boolean; },
  get Function() { return Function; },
  get Math() { return Math; },
  get Number() { return Number; },
  get Object() { return Object; },
  get Promise() { return Promise; },
  get Reflect() { return Reflect; },
  get RegExp() { return RegExp; },
  get String() { return String; },
  get Symbol() { return Symbol; },
  get TypeError() { return TypeError; },
};
