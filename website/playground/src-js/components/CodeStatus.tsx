import { useAtomValue } from "jotai";
import { useMemo } from "react";
import { compilerAtom } from "../state";
import { activeMappingAtom, SourceMapStatus } from "./SourceMapPanel";

export default function CodeStatus({ mapOpen }: { mapOpen: boolean }) {
  const { result, compiling, error } = useAtomValue(compilerAtom);
  const mapping = useAtomValue(activeMappingAtom);
  const outputSize = useMemo(
    () => new TextEncoder().encode(result?.code ?? "").length.toLocaleString(),
    [result?.code],
  );
  const errorCount = result?.diagnostics.filter(
    (item) => item.severity === "error",
  ).length;
  const failed = !!error || !!errorCount;
  const status = compiling
    ? result
      ? "Compiling…"
      : "Loading compiler…"
    : error
      ? "Compiler error"
      : errorCount
        ? `${errorCount} ${errorCount === 1 ? "error" : "errors"}`
        : "Compiled successfully";
  const ready = result && !compiling && !failed;

  return (
    <div role="status" className="flex min-w-0 items-center gap-1.75">
      {ready && mapOpen && mapping !== undefined ? (
        <SourceMapStatus row={mapping} />
      ) : (
        <>
          <span
            className={`size-1.25 shrink-0 rounded-full ${compiling ? "animate-pulse bg-accent motion-reduce:animate-none" : failed ? "bg-error" : "bg-success"}`}
          />
          <span className={`truncate ${failed ? "text-error" : ""}`}>
            {status}
          </span>
          {ready && (
            <span className="shrink-0" title="Generated code size">
              <span className="mr-1.75 text-subtle">·</span>
              {outputSize} bytes
            </span>
          )}
        </>
      )}
    </div>
  );
}
