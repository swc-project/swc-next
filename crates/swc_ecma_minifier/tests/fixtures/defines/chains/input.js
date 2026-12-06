export function f(a) {
  if (process.env.NODE_ENV !== "production") a("development");
  a(process.env["NODE_ENV"], process.env.NODE_ENV.length);
  a(process.env.NODE_ENV?.startsWith("prod"));
  return process.env.OTHER;
}
