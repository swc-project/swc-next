import { encode } from "@swc-next/protocol/ast/encode";
import { encodeGeneratorConfig } from "@swc-next/protocol/generator";

export function createApi(binding) {
  const { generateSync: __generateSync } = binding;

  function generateSync(program, options) {
    const generatorConfig = encodeGeneratorConfig(options);
    const code = __generateSync(...encode(program), generatorConfig);
    return { code };
  }

  return { generateSync };
}
