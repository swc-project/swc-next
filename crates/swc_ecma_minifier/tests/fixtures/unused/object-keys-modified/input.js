Object.keys = shim;
use(function () { const items = {}; const count = Object.keys(items).length; run(); });
