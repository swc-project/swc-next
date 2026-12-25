request(app)
  .get("/")
  .expect(500, {
    code: "MODULE_NOT_FOUND",
    message: "Cannot find module 'express-test-missing-engine'"
  }, done);
