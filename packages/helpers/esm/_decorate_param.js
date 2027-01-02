export function _decorate_param(index, decorator) {
  return (target, name) => { decorator(target, name, index); };
}
