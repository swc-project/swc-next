const publicKeys = ["_id"];
const replacer = publicKeys;
export const aliased = JSON.stringify({ _id: 1, _secret: 2 }, replacer);
const fields = ["_old"];
fields[0] = "_name";
export const updated = JSON.stringify({ _name: 3, _old: 4 }, fields);
const selected = [];
selected.push("_email");
export const pushed = JSON.stringify({ _email: 5, _phone: 6 }, selected);
