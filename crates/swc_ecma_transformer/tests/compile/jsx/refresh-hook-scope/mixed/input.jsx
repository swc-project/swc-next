const useExternal = () => {};
function App(useParameter) {
  const useLocal = () => {};
  useLocal();
  useParameter();
  useExternal();
}
