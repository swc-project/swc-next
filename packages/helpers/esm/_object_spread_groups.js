import { _object_spread } from "./_object_spread.js";
import { _object_spread_props } from "./_object_spread_props.js";

// Under pureGetters the caller can evaluate every group before copying.
// An empty property group between consecutive spreads is represented by null.
export function _object_spread_groups(target, ...groups) {
  for (let i = 0; i < groups.length; i += 2) {
    _object_spread(target, groups[i]);
    const props = groups[i + 1];
    if (props != null) _object_spread_props(target, props);
  }
  return target;
}
