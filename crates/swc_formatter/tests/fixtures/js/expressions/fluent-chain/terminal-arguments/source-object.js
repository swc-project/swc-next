res.status(400).json({
  error: "Email and password are both required",
  code: "E_VALIDATION",
});
