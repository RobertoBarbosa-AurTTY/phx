"use client";

import { indentWithTab } from "@codemirror/commands";
import { HighlightStyle, indentUnit, syntaxHighlighting } from "@codemirror/language";
import { markdown } from "@codemirror/lang-markdown";
import { yamlFrontmatter } from "@codemirror/lang-yaml";
import { Compartment, EditorState, RangeSetBuilder } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, keymap, ViewPlugin, type ViewUpdate } from "@codemirror/view";
import { styleTags, tags as t } from "@lezer/highlight";
import { basicSetup } from "codemirror";
import { useEffect, useRef } from "react";

const phxTheme = EditorView.theme(
  {
    "&": { height: "100%", backgroundColor: "var(--color-bg)", color: "var(--color-text)" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: "inherit", lineHeight: "1.65" },
    ".cm-content": { padding: "12px 0" },
    ".cm-line": { padding: "0 20px 0 12px" },
    ".cm-gutters": {
      backgroundColor: "var(--color-bg)",
      color: "color-mix(in srgb, var(--color-dim) 65%, transparent)",
      border: "none",
    },
    ".cm-lineNumbers .cm-gutterElement": { minWidth: "44px", padding: "0 8px 0 12px" },
    ".cm-foldGutter": { display: "none !important" },
    ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--color-selected) 55%, transparent)" },
    ".cm-activeLineGutter": { backgroundColor: "color-mix(in srgb, var(--color-selected) 55%, transparent)", color: "var(--color-accent)" },
    ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--color-accent)" },
    ".cm-selectionBackground, &.cm-focused .cm-selectionBackground": {
      backgroundColor: "color-mix(in srgb, var(--color-accent) 35%, transparent)",
    },
  },
  { dark: true },
);

const phxColors = HighlightStyle.define([
  { tag: t.heading, color: "var(--color-accent)", fontWeight: "bold" },
  { tag: t.strong, color: "var(--color-white)", fontWeight: "bold" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.monospace, color: "var(--color-green)" },
  { tag: [t.link, t.url], color: "var(--color-blue)" },
  { tag: t.quote, color: "var(--color-dim)" },
  { tag: t.definition(t.propertyName), color: "var(--color-blue)" },
  { tag: [t.processingInstruction, t.contentSeparator, t.meta, t.comment], color: "var(--color-dim)", fontWeight: "normal" },
  { tag: t.labelName, color: "var(--color-accent)" },
]);
/** The bullets get a color of their own; the other marks (#, **) stay dim. */
const bullets = { props: [styleTags({ "ListItem/ListMark": t.labelName })] };

/** A wrapped list item goes on under its text, not under the bullet. */
function hangingLines(view: EditorView): DecorationSet {
  const out = new RangeSetBuilder<Decoration>();
  for (const { from, to } of view.visibleRanges) {
    for (let pos = from; pos <= to; ) {
      const line = view.state.doc.lineAt(pos);
      const width = line.text.match(/^ *(?:(?:[-*+]|\d+[.)]) +)?/)![0].length;
      if (width) out.add(line.from, line.from, Decoration.line({ attributes: { style: `padding-left:calc(12px + ${width}ch);text-indent:-${width}ch` } }));
      pos = line.to + 1;
    }
  }
  return out.finish();
}
const hanging = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = hangingLines(view);
    }
    update(u: ViewUpdate) {
      if (u.docChanged || u.viewportChanged) this.decorations = hangingLines(u.view);
    }
  },
  { decorations: (p) => p.decorations },
);

/** Code editor for every .md: line numbers, Markdown and frontmatter colors, Tab indents. It fills its parent. */
export function CodeEditor({
  value,
  label,
  readOnly,
  onChange,
  onSave,
  onCursor,
  autoFocus = true,
}: {
  value: string;
  label: string;
  readOnly: boolean;
  onChange: (text: string) => void;
  onSave: () => void;
  onCursor?: (line: number, lines: number) => void;
  autoFocus?: boolean;
}) {
  const host = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const lock = useRef(new Compartment());
  const onChangeRef = useRef(onChange);
  const onSaveRef = useRef(onSave);
  const onCursorRef = useRef(onCursor);
  const valueRef = useRef(value);
  onChangeRef.current = onChange;
  onSaveRef.current = onSave;
  onCursorRef.current = onCursor;
  valueRef.current = value;

  useEffect(() => {
    const parent = host.current;
    if (!parent) return;
    const tell = (s: EditorState) => onCursorRef.current?.(s.doc.lineAt(s.selection.main.head).number, s.doc.lines);
    const view = new EditorView({
      parent,
      state: EditorState.create({
        doc: valueRef.current,
        extensions: [
          basicSetup,
          yamlFrontmatter({ content: markdown({ extensions: bullets }) }),
          syntaxHighlighting(phxColors),
          hanging,
          indentUnit.of("  "),
          EditorState.tabSize.of(2),
          EditorView.lineWrapping,
          phxTheme,
          keymap.of([
            indentWithTab,
            { key: "Mod-s", preventDefault: true, run: () => (onSaveRef.current(), true) },
          ]),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) onChangeRef.current(update.state.doc.toString());
            if (update.docChanged || update.selectionSet) tell(update.state);
          }),
          lock.current.of([EditorState.readOnly.of(readOnly), EditorView.editable.of(!readOnly)]),
          EditorView.contentAttributes.of({ "aria-label": label }),
        ],
      }),
    });
    viewRef.current = view;
    tell(view.state);
    if (!readOnly && autoFocus) view.focus();
    return () => {
      view.destroy();
      viewRef.current = null;
    };
    // The overlay remounts this component when the file label changes.
  }, [label]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    const current = view.state.doc.toString();
    if (current === value) return;
    view.dispatch({ changes: { from: 0, to: current.length, insert: value } });
  }, [value]);

  useEffect(() => {
    viewRef.current?.dispatch({
      effects: lock.current.reconfigure([EditorState.readOnly.of(readOnly), EditorView.editable.of(!readOnly)]),
    });
  }, [readOnly]);

  return <div ref={host} className="h-full overflow-hidden text-sm" />;
}
