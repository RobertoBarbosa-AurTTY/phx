import { expect, test } from "vitest";
import { type Architecture, type Card, EMPTY, GROUPS, KINDS, addCard, addLink, choose, drawLines, madeWith, moveLink, overlap, parse, progress, questions, remove, resolveTabPath, toMarkdown, wrongBox } from "./architecture";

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
  for (const part of ["## Web app", "- Architecture: MVC", "- Routing: File-based: each folder is an endpoint", "- Tests: Unit, E2E", "- Runs in: VPS", "- Calls Database: reads and writes", "\n#### Endpoints", "- Engine: **to decide**", "## Deploy: VPS", "- Containers: Docker", "## To decide"]) expect(text).toContain(part);
});

test("a card drawn in the box of a place where it does not run is noticed", () => {
  const places = [{ id: "vps", name: "VPS", spec: {}, notes: "", suggested: [] }];
  const cards = [card("a", "web", { place: "vps" }), card("b", "database", { place: "vps", x: 600 }), card("wa", "service", { x: 300 }), card("mail", "service", { x: 300, y: 300 })];
  expect(cards.map((c) => wrongBox(c, { cards, places })?.id)).toEqual([undefined, undefined, "vps", undefined]);
});

test("counts what is decided and what is left in each part", () => {
  const d = doc({ cards: [card("mail", "email"), card("db", "database", { place: "vps", spec: { engine: "MySQL" } })], places: [{ id: "vps", name: "VPS", spec: { containers: "Docker" }, notes: "", suggested: [] }], links: [{ from: "db", to: "mail", label: "" }] });
  const { left, done, total } = progress(d);
  expect(done).toBe(2);
  expect(left.get("vps")).toBe(2);
  expect(total).toBe(2 + [...left.values()].reduce((a, b) => a + b, 0));
  expect(progress(choose(d, d.places[0]!, "hosting", "VPS"))).toMatchObject({ done: 3, total });
});

const linkOf = (from: string, to: string, label = "") => ({ from, to, label });
test("a link is a soft curve between the sides that face each other", () => {
  const between = (b: { x: number; y: number }, label = "") => drawLines([card("a", "web"), card("b", "api", b)], [linkOf("a", "b", label)])[0]!;
  expect(between({ x: 320, y: 0 }).ends).toMatchObject({ from: { x: 206, y: 40 }, to: { x: 314, y: 40 } });
  expect(between({ x: -320, y: 0 }).ends).toMatchObject({ from: { x: -6, y: 40 }, to: { x: -114, y: 40 } });
  expect(between({ x: 0, y: 180 })).toMatchObject({ d: "M100 86C100 125.6 100 134.4 100 174", x: 100, y: 130 });
  // to the side even when it is further up than away: the name of the place is above the card
  expect(between({ x: 320, y: -400 }).ends.from).toMatchObject({ x: 206, y: 40 });
  // a long label on a short line leaves the arrow in sight
  expect(between({ x: 320, y: 0 }, "agendamentos").y).toBeLessThan(40);
  // one on top of the other: nothing breaks
  expect(between({ x: 0, y: 0 }).d).not.toContain("NaN");
});

test("links on the same side of a card leave side by side, in the order of where they go", () => {
  const cards = [card("api", "api"), card("low", "database", { x: 400, y: 300 }), card("high", "storage", { x: 400, y: -300 })];
  const [low, high] = drawLines(cards, [linkOf("api", "low"), linkOf("api", "high")]);
  expect(high!.ends.from.y).toBeLessThan(low!.ends.from.y);
  expect(drawLines(cards, [linkOf("api", "gone")])).toEqual([]);
});

test("one end of a link goes to another card, unless they are already linked", () => {
  const d = doc({ cards: [card("a", "web"), card("b", "api"), card("c", "database")], links: [linkOf("a", "b", "orders"), linkOf("b", "c")] });
  expect(moveLink(d, d.links[0]!, "to", "c").links[0]).toEqual(linkOf("a", "c", "orders"));
  expect(moveLink(d, d.links[0]!, "from", "c")).toBe(d);
  expect(moveLink(d, d.links[0]!, "to", "a")).toBe(d);
});

test("a part added by its technology comes with it decided", () => {
  expect(addCard(doc({}), "api", 0, 0, "Axum").doc.cards[0]!.spec).toEqual({ framework: "Axum", language: "Rust" });
  expect(addCard(doc({}), "service", 0, 0, "Stripe").doc.cards[0]).toMatchObject({ name: "Stripe", spec: { provider: "Stripe" } });
  for (const kind of Object.keys(KINDS) as (keyof typeof KINDS)[]) expect(madeWith(kind)?.options.length, kind).toBeGreaterThan(0);
});

test("the PRD, the SPEC and the rules of a part are kept, and reach the agents", () => {
  const d = doc({ cards: [card("api", "api", { prd: "# Why\n\nBook in a minute", notes: "- [ ] refuses a taken hour", rules: "- never use an ORM" })] });
  expect(parse(JSON.stringify(d)).doc).toEqual(d);
  const text = toMarkdown(d);
  for (const part of ["### PRD\n\n#### Why", "### SPEC\n\n- [ ] refuses", "### Rules\n\n- never use an ORM"]) expect(text).toContain(part);
});
