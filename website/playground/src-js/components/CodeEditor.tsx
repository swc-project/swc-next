import { useEffect, useRef, type RefObject } from "react";
import * as monaco from "monaco-editor/editor.js";
import "monaco-editor/features/register.all.js";
import { jsonDefaults } from "monaco-editor/languages/features/json/register.js";
import "monaco-editor/languages/definitions/typescript/register.js";
import "monaco-editor/languages/definitions/javascript/register.js";
import type { Diagnostic } from "@swc-next/protocol/ast/decode";
import type { EditorHighlight, SourceRange } from "../types";

// Read-only JSON needs tokenization without a separate language worker.
jsonDefaults.setModeConfiguration({ tokens: true });

globalThis.MonacoEnvironment = {
  getWorker: () =>
    new Worker(
      new URL("monaco-editor/editor/editor.worker.js", import.meta.url),
      { type: "module" },
    ),
};

// Use the same token colors for Monaco and the ESTree view.
export const editorPalette = {
  dark: {
    foreground: "#d0d6e0",
    keyword: "#bab6e3",
    string: "#b5c8b4",
    number: "#d4ba8c",
    type: "#d0c8ad",
    selection: "#35364b",
  },
  light: {
    foreground: "#000000",
    keyword: "#0000ff",
    string: "#a31515",
    number: "#098658",
    type: "#008080",
    selection: "#add6ff",
  },
};

function tokenRules(colors: typeof editorPalette.dark) {
  return [
    { token: "keyword", foreground: colors.keyword },
    { token: "string", foreground: colors.string },
    { token: "number", foreground: colors.number },
    { token: "type.identifier", foreground: colors.type },
    { token: "string.key.json", foreground: colors.foreground },
    { token: "string.value.json", foreground: colors.string },
    { token: "keyword.json", foreground: colors.keyword },
  ];
}

monaco.editor.defineTheme("workspace-dark", {
  base: "vs-dark",
  inherit: true,
  rules: [
    { token: "comment", foreground: "8a8f98" },
    ...tokenRules(editorPalette.dark),
  ],
  colors: {
    "editor.background": "#0b0c0d",
    "editor.foreground": editorPalette.dark.foreground,
    "editorLineNumber.foreground": "#747983",
    "editorLineNumber.activeForeground": "#a2a6af",
    "editor.lineHighlightBackground": "#111214",
    "editor.selectionBackground": editorPalette.dark.selection,
    "editor.inactiveSelectionBackground": "#272936",
    "editorWidget.background": "#191a1b",
    "editorWidget.border": "#292c31",
  },
});
monaco.editor.defineTheme("workspace-light", {
  base: "vs",
  inherit: true,
  rules: tokenRules(editorPalette.light),
  colors: {
    "editor.background": "#ffffff",
    "editor.foreground": editorPalette.light.foreground,
    "editor.selectionBackground": editorPalette.light.selection,
    "editor.lineHighlightBackground": "#f7f7f8",
    "editorLineNumber.foreground": "#797d85",
  },
});

export type Editor = monaco.editor.IStandaloneCodeEditor;

interface Props {
  editorRef?: RefObject<Editor | null>;
  value: string;
  language: string;
  theme: "dark" | "light";
  readOnly?: boolean;
  ariaLabel?: string;
  onChange?: (value: string) => void;
  onCursor?: (offset: number, line: number, column: number) => void;
  diagnostics?: Diagnostic[];
  selection?: SourceRange;
  highlights?: EditorHighlight[];
}

export default function CodeEditor({
  value,
  language,
  theme,
  readOnly = false,
  ariaLabel = readOnly ? "Generated code" : "Source code",
  editorRef,
  onChange,
  onCursor,
  diagnostics = [],
  selection,
  highlights = [],
}: Props) {
  const container = useRef<HTMLDivElement>(null);
  const localRef = useRef<Editor | null>(null);
  const instance = editorRef ?? localRef;
  const decorations = useRef<monaco.editor.IEditorDecorationsCollection | null>(
    null,
  );
  const callbacks = useRef({ onChange, onCursor });
  callbacks.current = { onChange, onCursor };

  useEffect(() => {
    const model = monaco.editor.createModel(value, language);
    const editor = monaco.editor.create(container.current!, {
      model,
      readOnly,
      theme: `workspace-${theme}`,
      automaticLayout: true,
      fontSize: 15,
      lineHeight: 26,
      fontFamily: '"SFMono-Regular", Consolas, "Liberation Mono", monospace',
      padding: { top: 24, bottom: 24 },
      guides: { bracketPairs: false },
      bracketPairColorization: { enabled: false },
      minimap: { enabled: false },
      scrollBeyondLastLine: false,
      smoothScrolling: true,
      renderLineHighlight: readOnly ? "none" : "line",
      lineNumbersMinChars: 3,
      folding: true,
      glyphMargin: false,
      overviewRulerLanes: 0,
      hideCursorInOverviewRuler: true,
      contextmenu: true,
      wordWrap: "off",
      tabSize: 2,
      ariaLabel,
    });
    instance.current = editor;
    decorations.current = editor.createDecorationsCollection();
    const content = editor.onDidChangeModelContent(() =>
      callbacks.current.onChange?.(model.getValue()),
    );
    const cursor = editor.onDidChangeCursorPosition(({ position }) =>
      callbacks.current.onCursor?.(
        model.getOffsetAt(position),
        position.lineNumber,
        position.column,
      ),
    );
    return () => {
      decorations.current?.clear();
      decorations.current = null;
      content.dispose();
      cursor.dispose();
      editor.dispose();
      model.dispose();
      instance.current = null;
    };
    // The model lives for this panel's lifetime; prop changes are applied below.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const editor = instance.current;
    if (editor && editor.getValue() !== value) editor.setValue(value);
  }, [value]);
  useEffect(() => {
    const model = instance.current?.getModel();
    if (model) monaco.editor.setModelLanguage(model, language);
  }, [language]);
  useEffect(() => {
    monaco.editor.setTheme(`workspace-${theme}`);
  }, [theme]);
  useEffect(() => {
    const model = instance.current?.getModel();
    if (!model) return;
    monaco.editor.setModelMarkers(
      model,
      "swc-next",
      diagnostics.map((item) => {
        const start = model.getPositionAt(item.start);
        const end = model.getPositionAt(Math.max(item.end, item.start + 1));
        return {
          startLineNumber: start.lineNumber,
          startColumn: start.column,
          endLineNumber: end.lineNumber,
          endColumn: end.column,
          message: item.message + (item.help ? `\n${item.help}` : ""),
          severity:
            item.severity === "error"
              ? monaco.MarkerSeverity.Error
              : item.severity === "warning"
                ? monaco.MarkerSeverity.Warning
                : monaco.MarkerSeverity.Info,
        };
      }),
    );
  }, [diagnostics, value]);
  useEffect(() => {
    const editor = instance.current;
    const model = editor?.getModel();
    if (!selection || !editor || !model) return;
    const start = model.getPositionAt(selection.start);
    const end = model.getPositionAt(selection.end);
    const range = new monaco.Range(
      start.lineNumber,
      start.column,
      end.lineNumber,
      end.column,
    );
    editor.setSelection(range);
    editor.revealRangeInCenterIfOutsideViewport(range);
  }, [selection]);
  useEffect(() => {
    const collection = decorations.current;
    const model = instance.current?.getModel();
    if (!collection || !model) return;
    if (highlights.length === 0) {
      collection.clear();
      return;
    }
    collection.set(
      highlights.map((item) => {
        const start = model.getPositionAt(item.range.start);
        const end = model.getPositionAt(
          Math.max(item.range.end, item.range.start),
        );
        return {
          range: new monaco.Range(
            start.lineNumber,
            start.column,
            end.lineNumber,
            end.column,
          ),
          options: {
            inlineClassName:
              item.kind === "scope"
                ? undefined
                : `semantic-hl-${item.kind}`,
            className:
              item.kind === "scope" ? "semantic-hl-scope" : undefined,
            hoverMessage: item.label ? { value: item.label } : undefined,
          },
        };
      }),
    );
  }, [highlights, value]);

  return (
    <div
      ref={container}
      className="h-full min-h-0 min-w-0 flex-1 overflow-hidden"
    />
  );
}
