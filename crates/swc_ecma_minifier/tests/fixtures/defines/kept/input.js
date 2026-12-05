function f(DEBUG, process) {
  return [DEBUG, process.env.NODE_ENV];
}
DEBUG = 1;
process.env.NODE_ENV = "test";
delete process.env.NODE_ENV;
process?.env.NODE_ENV;
with (o) DEBUG;
