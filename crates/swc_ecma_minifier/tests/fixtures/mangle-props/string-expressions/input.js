export const list = { addItem() {}, dropItem() {}, keptItem: 1 };
export const pick = (on) => list[on ? "addItem" : "dropItem"];
export const has = (on) => (on, "addItem") in list;
export const kept = `keptItem` in list;
