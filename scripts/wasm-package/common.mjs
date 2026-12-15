import { readFile } from "node:fs/promises";
import path from "node:path";

import { DEFAULT_OPTIONS, TARGET } from "./constants.mjs";

export function bindingFileNames(binaryName) {
  return {
    wasm: `${binaryName}.wasm`,
    bridge: `${binaryName}.bridge.mjs`,
    node: `${binaryName}.node.mjs`,
    browser: `${binaryName}.browser.mjs`,
    module: `${binaryName}.module.mjs`,
    runtime: `${binaryName}.runtime.mjs`,
  };
}

export async function readContext(userOptions) {
  const options = {
    cwd: process.cwd(),
    ...DEFAULT_OPTIONS,
    ...userOptions,
  };
  const packageJsonPath = path.resolve(options.cwd, options.packageJsonPath);
  const packageDirectory = path.dirname(packageJsonPath);
  const packageJson = await readJson(packageJsonPath, "package.json");
  const config = options.configPath
    ? await readJson(
        path.resolve(options.cwd, options.configPath),
        "WebAssembly package config",
      )
    : packageJson.wasm;

  validateConfig(packageJson, config);
  if (options.tagStyle !== "npm" && options.tagStyle !== "lerna") {
    fail(`unsupported tag style: ${options.tagStyle}`);
  }

  const bindingDirectory = options.directOutput
    ? path.resolve(options.cwd, options.npmDir)
    : path.resolve(options.cwd, options.npmDir, TARGET);
  const hasApi = Array.isArray(config.exports) && config.exports.length > 0;
  return {
    bindingDirectory,
    config,
    hasApi,
    names: bindingFileNames(config.binaryName),
    options,
    packageDirectory,
    packageJson,
    packageJsonPath,
  };
}

function validateConfig(packageJson, config) {
  if (!packageJson || typeof packageJson !== "object") {
    fail("package.json must contain an object");
  }
  if (typeof packageJson.name !== "string" || packageJson.name.length === 0) {
    fail("package.json must contain a package name");
  }
  if (
    typeof packageJson.version !== "string" ||
    packageJson.version.length === 0
  ) {
    fail("package.json must contain a package version");
  }
  if (!config || typeof config !== "object" || Array.isArray(config)) {
    fail("package.json must contain a wasm configuration");
  }
  if (
    typeof config.binaryName !== "string" ||
    !/^[A-Za-z0-9_-]+$/.test(config.binaryName)
  ) {
    fail("wasm.binaryName must be a non-empty file name");
  }
  if (
    typeof config.packageName !== "string" ||
    config.packageName.length === 0
  ) {
    fail("wasm.packageName must be a non-empty package name");
  }
  for (const field of ["exports", "bindingExports", "reexports", "subpaths"]) {
    if (
      config[field] !== undefined &&
      (!Array.isArray(config[field]) ||
        config[field].some(
          (item) => typeof item !== "string" || item.length === 0,
        ))
    ) {
      fail(`wasm.${field} must be an array of non-empty strings`);
    }
  }
}

export function generatedFiles(context) {
  const manifest = bindingManifest(context);
  const files = new Map([
    ["package.json", `${JSON.stringify(manifest, null, 2)}\n`],
    ["README.md", bindingReadme(context)],
  ]);
  if (context.hasApi) {
    files.set("browser.js", wrapperEntry(context, context.names.browser));
    files.set("node.js", wrapperEntry(context, context.names.node));
    files.set("module.js", wrapperEntry(context, context.names.module));
  }
  return files;
}

function wrapperEntry(context, bindingFile) {
  const bindingExports = ["default", ...(context.config.bindingExports ?? [])];
  const lines = [
    `import * as binding from "./${bindingFile}";`,
    `import { createApi } from "./api.js";`,
    "",
    `export { ${bindingExports.join(", ")} } from "./${bindingFile}";`,
  ];
  for (const specifier of context.config.reexports ?? []) {
    lines.push(`export * from ${JSON.stringify(specifier)};`);
  }
  lines.push(
    `export const { ${context.config.exports.join(", ")} } = createApi(binding);`,
    "",
  );
  return lines.join("\n");
}

function resolveDependencies(packageJson) {
  const entries = Object.entries(packageJson.dependencies ?? {});
  if (entries.length === 0) return undefined;
  return Object.fromEntries(
    entries.map(([name, range]) => {
      if (range === "workspace:*") return [name, packageJson.version];
      if (
        typeof range === "string" &&
        (range.startsWith("workspace:") || range.startsWith("catalog:"))
      ) {
        fail(
          `unsupported dependency protocol for ${name} in ${packageJson.name}: ${range}`,
        );
      }
      return [name, range];
    }),
  );
}

function bindingManifest(context) {
  const packageJson = context.packageJson;
  const bindingExports = {
    types: "./binding.d.ts",
    unpkg: `./${context.names.browser}`,
    webpack: `./${context.names.module}`,
    browser: `./${context.names.browser}`,
    node: `./${context.names.node}`,
    default: `./${context.names.module}`,
  };
  const wasmFiles = [
    context.names.bridge,
    context.names.node,
    context.names.browser,
    context.names.module,
    context.names.runtime,
    context.names.wasm,
  ];

  if (!context.hasApi) {
    return removeUndefined({
      name: context.config.packageName,
      version: packageJson.version,
      description: packageJson.description,
      type: "module",
      main: `./${context.names.node}`,
      types: "./binding.d.ts",
      exports: {
        ".": bindingExports,
        "./binding": bindingExports,
        "./package.json": "./package.json",
      },
      files: ["binding.d.ts", ...wasmFiles],
      keywords: packageJson.keywords,
      author: packageJson.author,
      authors: packageJson.authors,
      homepage: packageJson.homepage,
      license: packageJson.license,
      repository: packageJson.repository,
      bugs: packageJson.bugs,
      publishConfig: packageJson.publishConfig,
    });
  }

  const subpaths = context.config.subpaths ?? [];
  const subpathExports = Object.fromEntries(
    subpaths.map((subpath) => [
      `./${subpath}`,
      {
        types: `./${subpath}.d.ts`,
        "module-sync": `./${subpath}.js`,
        default: `./${subpath}.js`,
      },
    ]),
  );
  const subpathFiles = subpaths.flatMap((subpath) => [
    `${subpath}.js`,
    `${subpath}.d.ts`,
  ]);

  return removeUndefined({
    name: context.config.packageName,
    version: packageJson.version,
    description: packageJson.description,
    type: "module",
    main: "./node.js",
    types: "./index.d.ts",
    exports: {
      ".": {
        types: "./index.d.ts",
        unpkg: "./browser.js",
        webpack: "./module.js",
        browser: "./browser.js",
        node: "./node.js",
        default: "./module.js",
      },
      ...subpathExports,
      "./binding": bindingExports,
      "./package.json": "./package.json",
    },
    files: [
      "api.js",
      "binding.d.ts",
      "browser.js",
      "index.d.ts",
      "module.js",
      "node.js",
      ...subpathFiles,
      ...wasmFiles,
    ],
    dependencies: resolveDependencies(packageJson),
    keywords: packageJson.keywords,
    author: packageJson.author,
    authors: packageJson.authors,
    homepage: packageJson.homepage,
    license: packageJson.license,
    repository: packageJson.repository,
    bugs: packageJson.bugs,
    publishConfig: packageJson.publishConfig,
  });
}

function bindingReadme(context) {
  if (!context.hasApi) {
    return `# \`${context.config.packageName}\`\n\nThis is the ${TARGET} binding for \`${context.packageJson.name}\`.\n`;
  }
  const exampleExport = context.config.exports[0];
  return [
    `# \`${context.config.packageName}\``,
    "",
    `WebAssembly package for \`${context.packageJson.name}\`. Works in browsers, bundlers, and Node.js (including as a fallback binding for \`${context.packageJson.name}\`). Running the binary requires WebAssembly SIMD support.`,
    "",
    "```js",
    `import init, { ${exampleExport} } from "${context.config.packageName}";`,
    "",
    "await init();",
    "```",
    "",
  ].join("\n");
}

export async function readJson(file, description) {
  let content;
  try {
    content = await readFile(file, "utf8");
  } catch (error) {
    fail(`cannot read ${description} at ${file}: ${error.message}`);
  }
  try {
    return JSON.parse(content);
  } catch (error) {
    fail(`cannot parse ${description} at ${file}: ${error.message}`);
  }
}

function removeUndefined(object) {
  return Object.fromEntries(
    Object.entries(object).filter(([, value]) => value !== undefined),
  );
}

export function fail(message) {
  throw new Error(`wasm-package: ${message}`);
}
