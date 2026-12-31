export function logout(cookie, sessions) {
  var user = sessions.userOf(cookie);
  var entry = { at: Date.now(), text: /* @__PURE__ */ "logout of ".concat(user) };
  sessions.revoke(cookie);
}
export function report(read, send) {
  var message = read();
  var entry = [Date.now(), /*#__PURE__*/ new Error(message), send()];
}
export function nested(read, send) {
  var message = read();
  var entry = [Date.now(), /*#__PURE__*/ wrap(/*#__PURE__*/ "".concat(message), send())];
}
export function key(read) {
  var message = read();
  var entry = { at: Date.now(), [/*#__PURE__*/ "key".concat(message)]: true };
}
