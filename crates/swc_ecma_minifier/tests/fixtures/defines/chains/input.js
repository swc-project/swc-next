export function f(a) {
  if (process.env.NODE_ENV !== "production") a("development");
  a(process.env["NODE_ENV"], process.env.NODE_ENV.length);
  return process.env.OTHER;
}
