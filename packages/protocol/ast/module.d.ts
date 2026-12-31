import type { ImportExpression, MetaProperty, Program } from "@swc-next/types";
import type { ModuleRecord } from "@swc-next/types/module";

export declare function buildModuleRecord(
  program: Program,
  rawDynamicImports?: readonly ImportExpression[],
  rawImportMetas?: readonly MetaProperty[],
): ModuleRecord;
