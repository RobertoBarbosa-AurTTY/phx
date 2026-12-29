import { expect, test } from "bun:test";
import { type Architecture, type Card, EMPTY, GROUPS, KINDS, addCard, addLink, choose, overlap, parse, questions, remove, resolveTabPath, toMarkdown, wrongBox } from "./architecture";

const card = (id: string, kind: Card["kind"], more: Partial<Card> = {}): Card => ({ id, kind, name: id, x: 0, y: 0, spec: {}, notes: "", suggested: [], ...more });
const doc = (more: Partial<Architecture>): Architecture => ({ ...EMPTY, name: "Shop", ...more });
const said = (d: Architecture, id: string) => questions(d).filter((q) => q.about === id).map((q) => q.text).join("\n");

test("resolveTabPath expands ~ and normalizes, and refuses a path that is not absolute or escapes the root", () => {
  const home = "/home/aurtty";
  expect(resolveTabPath("~", home)).toBe(home);
  expect(resolveTabPath("~/projetos/app", home)).toBe("/home/aurtty/projetos/app");
  expect(resolveTabPath("/mnt/work/repo", home)).toBe("/mnt/work/repo"); // a project outside home is still a valid path; the allowlist decides if it may be read
  expect(resolveTabPath("/home/aurtty/a/../b", home)).toBe("/home/aurtty/b"); // .. resolved, no escaping later
  expect(resolveTabPath("/a/b/./c//d", home)).toBe("/a/b/c/d");
  // not a folder of this computer
  expect(resolveTabPath("relative/path", home)).toBeUndefined();
  // climbing above the root never produces a path
  expect(resolveTabPath("/../../etc", home)).toBeUndefined();
  // .. that stays within the root just normalizes (to a path outside home); the allowlist, not this, refuses reading it
  expect(resolveTabPath("~/../../etc", home)).toBe("/etc");
});

test("every kind sits in exactly one palette group", () => {
  const inGroups = GROUPS.flatMap((g) => g.kinds);
  expect([...inGroups].sort()).toEqual((Object.keys(KINDS) as (keyof typeof KINDS)[]).sort());
  expect(new Set(inGroups).size).toBe(inGroups.length); // no kind is listed twice
});

test("a managed part is not asked where it runs; one that runs somewhere is", () => {
  const managed = doc({ cards: [card("cdn", "cdn", { spec: { provider: "Cloudflare", serves: ["Static assets"] } })] });
  expect(said(managed, "cdn")).not.toContain("Where does it run");
  const hosted = doc({ cards: [card("api", "api")] });
  expect(said(hosted, "api")).toContain("Where does it run");
});

test("what the page writes, it reads back", () => {
  const d = doc({ cards: [card("web", "web", { spec: { language: "TypeScript", tests: ["Unit"] }, place: "vps", suggested: ["language"] })], places: [{ id: "vps", name: "VPS", spec: {}, notes: "", suggested: [] }] });
  expect(parse(JSON.stringify(d))).toEqual({ doc: d, problems: [] });
});

test("says everything that is wrong in the file, and never half reads it", () => {
  expect(parse("{").doc).toBeUndefined();
  const bad = parse(JSON.stringify({ name: "x", cards: [{ id: "A b", kind: "server", name: "", x: "1", y: 0 }, { ...card("db", "database"), spec: { colour: "red" }, place: "moon" }, { ...card("api", "api"), spec: { tests: "Unit" } }], links: [{ from: "db", to: "db" }] }));
  expect(bad.doc).toBeUndefined();
  for (const part of ["cards[0].id", "cards[0].kind", "cards[0].name", "cards[0].x", "cards[1].spec.colour", 'no place "moon"', "cards[2].spec.tests", "links[0]"]) expect(bad.problems.join("\n")).toContain(part);
});

test("new cards never land on another, and removing one takes its links", () => {
  const one = addCard(doc({}), "web", 3, 7);
  const two = addCard(one.doc, "web", 3, 7);
  expect(two.id).toBe("web-2");
  expect(overlap(two.doc.cards[0]!, two.doc.cards[1]!)).toBe(false);
  const linked = addLink(addLink(two.doc, "web", "web-2"), "web-2", "web");
  expect(linked.links).toHaveLength(1);
  expect(remove(linked, "web")).toMatchObject({ links: [], cards: [{ id: "web-2" }] });
});

test("asks what horizontal means, until one way is chosen", () => {
  const d = doc({ cards: [card("db", "database", { spec: { engine: "MySQL", scaling: "horizontal" } })] });
  expect(said(d, "db")).toContain("Horizontal in which way?");
  expect(said(choose(d, d.cards[0]!, "scaling", "Horizontal: read replicas"), "db")).not.toContain("Horizontal");
  const sharded = choose(d, d.cards[0]!, "scaling", "Horizontal: sharding");
  expect(said(sharded, "db")).toContain("which column");
  expect(said({ ...sharded, cards: [{ ...sharded.cards[0]!, notes: "Shard key: shop_id" }] }, "db")).not.toContain("which column");
});

test("choosing a field makes it the user's", () => {
  const d = doc({ cards: [card("db", "database", { spec: { engine: "MySQL" }, suggested: ["engine"] })] });
  expect(toMarkdown(d)).toContain("- Engine: MySQL _(suggested by the AI, not confirmed)_");
  expect(toMarkdown(choose(d, d.cards[0]!, "engine", "MariaDB"))).toContain("- Engine: MariaDB\n");
});

test("the text for the agents has the choices, the links and what is left to decide", () => {
  const d = doc({
    cards: [card("web", "web", { name: "Web app", spec: { language: "TypeScript", architecture: "MVC", routing: "File-based: each folder is an endpoint", tests: ["Unit", "E2E"] }, notes: "## Endpoints\n\nPOST /bookings", place: "vps" }), card("db", "database", { name: "Database" })],
    links: [{ from: "web", to: "db", label: "reads and writes" }],
    places: [{ id: "vps", name: "VPS", spec: { containers: "Docker" }, notes: "", suggested: [] }],
  });
  const text = toMarkdown(d);
  for (const part of ["## Web app", "- Architecture: MVC", "- Routing: File-based: each folder is an endpoint", "- Tests: Unit, E2E", "- Runs in: VPS", "- Calls Database: reads and writes", "\n### Endpoints", "- Engine: **to decide**", "## Deploy: VPS", "- Containers: Docker", "## To decide"]) expect(text).toContain(part);
});

test("a card drawn in the box of a place where it does not run is noticed", () => {
  const places = [{ id: "vps", name: "VPS", spec: {}, notes: "", suggested: [] }];
  const cards = [card("a", "web", { place: "vps" }), card("b", "database", { place: "vps", x: 600 }), card("wa", "service", { x: 300 }), card("mail", "service", { x: 300, y: 300 })];
  expect(cards.map((c) => wrongBox(c, { cards, places })?.id)).toEqual([undefined, undefined, "vps", undefined]);
});
