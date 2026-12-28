import { Braces, ChevronsDownUp, ChevronsUpDown, ListTree } from "lucide-react";
import {
  memo,
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
  type RefObject,
} from "react";
import { Range, editor } from "monaco-editor/editor.js";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { findPath, onPath, type AstViewProps } from "../ast";
import {
  astAutoFocusAtom,
  astExpandedAtom,
  astExpansionModeAtom,
  astJsonAtom,
  astPositionsAtom,
  compilingAtom,
} from "../state";
import type { SourceRange } from "../types";
import AstJson from "./AstJson";
import AstTree from "./AstTree";
import type { Editor } from "./CodeEditor";
import Toggle from "./Toggle";

function editorRange(input: Editor, range: SourceRange) {
  const model = input.getModel()!;
  return Range.fromPositions(
    model.getPositionAt(range.start),
    model.getPositionAt(range.end),
  );
}

/*
 * AST Explorer by @sxzz inspired the Tree/JSON switch, auto focus, and
 * hover previews in this panel.
 * https://github.com/sxzz/ast-explorer/blob/c5401c88439446ef15c7c99d78f74832d546a264/app/components/output/Container.vue#L80-L107
 * https://github.com/sxzz/ast-explorer/blob/c5401c88439446ef15c7c99d78f74832d546a264/app/components/ast/Property.vue#L40-L164
 * https://github.com/sxzz/ast-explorer/blob/c5401c88439446ef15c7c99d78f74832d546a264/app/components/output/Json.vue#L56-L102
 */
export default memo(function AstPanel({
  input,
  ast,
}: {
  input: RefObject<Editor | null>;
  ast: AstViewProps["ast"];
}) {
  const compiling = useAtomValue(compilingAtom);
  const [json, setJson] = useAtom(astJsonAtom);
  const [autoFocus, setAutoFocus] = useAtom(astAutoFocusAtom);
  const setExpanded = useSetAtom(astExpandedAtom);
  const setMode = useSetAtom(astExpansionModeAtom);
  const [positions, setPositions] = useAtom(astPositionsAtom);
  // The highlighted node can change without expanding or scrolling either view.
  const [active, setActive] = useState<string>();
  const [focus, setFocus] = useState<{ path?: string }>({});
  const preview = useRef<editor.IEditorDecorationsCollection | null>(null);

  useLayoutEffect(() => {
    const source = input.current;
    if (!source || compiling) return;
    const model = source.getModel()!;
    const decorations = source.createDecorationsCollection();
    preview.current = decorations;
    function follow(selection: Range | null, reveal = false) {
      if (!selection) return;
      const start = selection.getStartPosition();
      // Keyboard navigation and tab changes only have a caret, not a mouse range.
      const atWordEnd =
        selection.isEmpty() &&
        model.getWordAtPosition(start)?.endColumn === start.column;
      const path = findPath(
        ast,
        model.getOffsetAt(start) - (atWordEnd ? 1 : 0),
        model.getOffsetAt(selection.getEndPosition()),
      );
      setActive(path);
      if (!autoFocus) return;
      setFocus((previous) =>
        !reveal && previous.path === path ? previous : { path },
      );
      if (json) return;
      // A new source navigation can reopen a manually collapsed ancestor.
      setExpanded((previous) => {
        const closed = Object.keys(previous).filter(
          (key) => !previous[key] && onPath(key, path),
        );
        if (!closed.length) return previous;
        const next = { ...previous };
        for (const key of closed) delete next[key];
        return next;
      });
    }
    follow(source.getSelection(), true);
    const cursor = source.onDidChangeCursorSelection(
      ({ source, selection }) => {
        if (source !== "ast" && source !== "mouse") follow(selection);
      },
    );
    // Clicking the same position again does not fire a selection change.
    const mouse = source.onMouseUp(({ target }) => {
      if (
        target.type !== editor.MouseTargetType.CONTENT_TEXT &&
        target.type !== editor.MouseTargetType.CONTENT_EMPTY
      )
        return;
      const selection = source.getSelection();
      // Use the character under the pointer, even on the right half of a token.
      follow(selection?.isEmpty() ? target.range : selection, true);
    });
    return () => {
      cursor.dispose();
      mouse.dispose();
      decorations.clear();
      preview.current = null;
    };
  }, [ast, compiling, input, setExpanded, autoFocus, json]);

  const onPreview = useCallback(
    (range?: SourceRange) => {
      const source = input.current;
      if (!range || !source) return preview.current?.clear();
      preview.current?.set([
        {
          range: editorRange(source, range),
          options: { className: "ast-preview" },
        },
      ]);
    },
    [input],
  );

  const onSelect = useCallback(
    (path: string, range: SourceRange) => {
      const source = input.current;
      if (compiling || !source) return;
      const span = editorRange(source, range);
      setActive(path);
      source.setSelection(span, "ast");
      source.revealRangeInCenterIfOutsideViewport(span);
      // Leave the JSON editor focused so text selection and copying still work.
      if (!json) source.focus();
    },
    [input, compiling, json],
  );

  const View = json ? AstJson : AstTree;
  return (
    <>
      <div className="flex min-h-11 shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-b border-border px-3 py-1.5 text-xs text-muted @max-[410px]:gap-x-2 @max-[410px]:px-2 @max-[375px]:gap-x-1">
        <div
          className="flex gap-0.5 rounded-lg border border-border bg-sidebar p-0.5"
          role="group"
          aria-label="AST view"
        >
          {(["Tree", "JSON"] as const).map((view) => {
            const isJson = view === "JSON";
            const Icon = isJson ? Braces : ListTree;
            return (
              <button
                key={view}
                title={view + " view"}
                aria-label={view + " view"}
                aria-pressed={json === isJson}
                className="flex h-6.5 items-center justify-center gap-1.5 rounded-[5px] px-2 font-medium hover:text-heading aria-pressed:bg-card aria-pressed:text-heading aria-pressed:shadow-sm aria-pressed:ring-1 aria-pressed:ring-border @max-[490px]:px-1.5"
                onClick={() => setJson(isJson)}
              >
                <Icon size={15} />
                <span className="@max-[490px]:hidden">{view}</span>
              </button>
            );
          })}
        </div>
        <span className="h-4 w-px bg-border @max-[410px]:hidden" />
        <Toggle
          inline
          label="Auto focus"
          checked={autoFocus}
          onChange={setAutoFocus}
        />
        {!json && (
          <>
            <Toggle
              inline
              label="Positions"
              checked={positions}
              onChange={setPositions}
            />
            <div className="ml-auto flex items-center gap-0.5">
              <button
                className="inline-flex size-8 shrink-0 items-center justify-center rounded-[5px] bg-transparent p-0 text-muted enabled:hover:bg-hover enabled:hover:text-heading"
                title="Expand all"
                aria-label="Expand all"
                onClick={() => {
                  setMode("all");
                  setExpanded({});
                }}
              >
                <ChevronsUpDown size={14} />
              </button>
              <button
                className="inline-flex size-8 shrink-0 items-center justify-center rounded-[5px] bg-transparent p-0 text-muted enabled:hover:bg-hover enabled:hover:text-heading"
                title="Collapse all"
                aria-label="Collapse all"
                onClick={() => {
                  setMode("none");
                  setFocus({});
                  setActive(undefined);
                  setExpanded({});
                }}
              >
                <ChevronsDownUp size={14} />
              </button>
            </div>
          </>
        )}
      </div>
      <View
        ast={ast}
        active={active}
        focus={focus}
        autoFocus={autoFocus}
        onPreview={onPreview}
        onSelect={onSelect}
      />
    </>
  );
});
