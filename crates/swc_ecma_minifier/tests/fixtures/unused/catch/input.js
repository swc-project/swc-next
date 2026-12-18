export function a() { try { b(); } catch (e) { return 1; } }
export function c() { try { b(); } catch (e) { return e; } }
export function d() { try { b(); } catch ({ message }) { return 1; } }
export function f() { try { b(); } catch (e) { if (0) g(e); return 1; } }
export function h() { try { b(); } catch (e) { return () => e; } }
export function i() { try { b(); } catch (e) { var e = 1; } return e; }
export function j() { try { b(); } catch (e) { for (var e in b); } return e; }
export function k() { try { b(); } catch (e) { var { l: e } = b; } return e; }
export function l() { try { b(); } catch (e) { const m = e; } }
export function n() { try { b(); } catch (e) { b(() => { const e = 1; return e; }); } }
