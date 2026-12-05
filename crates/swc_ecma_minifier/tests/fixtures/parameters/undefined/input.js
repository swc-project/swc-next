(function (window, undefined) { use(window.document, undefined, typeof undefined); })(window);
(function (first, second) { use(first, second); })(...list);
(function (first, second) { second = 1; use(first, second); })(1);
(function (first, second) { var second; use(first, second); })(1);
(function (first, second, third) { use(first, second); })(1);
(function (first, second) { eval("use(second)"); })(1);
(function (first = second, second) { use(first); })();
