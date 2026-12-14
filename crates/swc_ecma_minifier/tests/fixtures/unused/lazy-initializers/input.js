(() => {
  var __getOwnPropNames = Object.getOwnPropertyNames;
  var __esm = (fn, res) => function __init() {
    return fn && (res = (0, fn[__getOwnPropNames(fn)[0]])(fn = 0)), res;
  };
  var online, offline, payload;
  var init_online = __esm({ "online.js"() { online = "https://example.com/model.glb"; } });
  var init_payload = __esm({ "model.glb"() { payload = "data:application/octet-stream;base64,AAAA"; } });
  var init_offline = __esm({ "offline.js"() { init_payload(); offline = payload; } });
  var isOnline = "online" === "online";
  var model;
  if (isOnline) { model = (init_online(), online); } else { model = (init_offline(), offline); }
  console.log(model);
})();
