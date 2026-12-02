const select = (state) => ({
  users: R.compose(R.filter(R.propEq("status", "active")), R.values)(state, users),
});
