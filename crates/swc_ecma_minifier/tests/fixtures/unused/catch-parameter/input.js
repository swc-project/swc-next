function a() { try { throw 1; } catch (e) { var e = 2; return e; } }
function b() { try { throw 1; } catch (e) { var e = 2; use(e); } }
function c() { try { throw 1; } catch (e) { { var e = 2; } return e; } }
function d() { try { throw 1; } catch (e) { var q = 2; } }
function f() { try { throw 1; } catch (e) { var e = 2; } return e; }
