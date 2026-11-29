import { performance } from "node:perf_hooks";
import { emptyVisitor } from "./empty/js.mjs";
import { envVisitor } from "./env/js.mjs";
import { reactVisitor } from "./react/js.mjs";
import { styledVisitor } from "./styled/js.mjs";

export function jsPlugins(names, metrics) {
  const count = metrics ? () => metrics.edits++ : () => {};
  return names.map((name, index) => {
    const create = { styled: styledVisitor, react: reactVisitor, env: envVisitor, empty: emptyVisitor }[name];
    const visitor = create(count);
    if (metrics && index === 0) {
      const enter = visitor.Program?.enter;
      visitor.Program = { ...visitor.Program, enter(node, context) {
        metrics.start = performance.now();
        enter?.(node, context);
      } };
    }
    if (metrics && index === names.length - 1) {
      const leave = visitor.Program?.leave;
      visitor.Program = { ...visitor.Program, leave(node, context) {
        leave?.(node, context);
        metrics.ns += (performance.now() - metrics.start) * 1e6;
        metrics.passes++;
      } };
    }
    return { name, visitor };
  });
}
