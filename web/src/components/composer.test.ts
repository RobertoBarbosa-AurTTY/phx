import { expect, test } from "bun:test";
import { createElement, createRef } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { Blocks } from "./chat/blocks";
import { Composer, type Draft, EMPTY } from "./composer";
import type { Block } from "@/lib/engine";

const none = () => {};
const box = (draft: Draft, busy: boolean, agents = false) =>
  renderToStaticMarkup(createElement(Composer, { draft, busy, agents, onChange: none, onSend: none, onStop: none, onToggleMode: none, onProblem: none, commands: [], placeholder: "", voice: { on: false, toggle: none }, inputRef: createRef<HTMLTextAreaElement>() }));

test("while it answers, stop is there with or without text", () => {
  expect(box(EMPTY, true)).toContain("Stop the answer");
  expect(box(EMPTY, true)).not.toContain("Add to the queue");
  const typed = box({ ...EMPTY, text: "more" }, true);
  expect(typed).toContain("Stop the answer");
  expect(typed).toContain("Add to the queue");
  expect(box(EMPTY, false)).not.toContain("Stop the answer");
  expect(box(EMPTY, false, true)).toContain("Stop the answer");
});

test("editing says what will be replaced", () => {
  const html = box({ ...EMPTY, text: "fixed", editing: { id: "b1", pictures: true } }, false);
  expect(html).toContain("editing a sent message");
  expect(html).toContain("attach its pictures again");
});

test("only a saved prompt can be edited, and not while it answers", () => {
  const blocks: Block[] = [{ kind: "user", id: "b1", text: "saved", uuid: "u1" }, { kind: "user", id: "b2", text: "taken in" }];
  const draw = (busy: boolean) => renderToStaticMarkup(createElement(Blocks, { blocks, busy, details: false, ask: none, onReply: none, onEdit: none }));
  expect(draw(false).split("Edit this message")).toHaveLength(2);
  expect(draw(true)).not.toContain("Edit this message");
});
