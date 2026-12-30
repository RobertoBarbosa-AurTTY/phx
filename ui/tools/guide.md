# The architecture of a project

You draw a first version; the user then changes it on phx's architecture page. Write the files in English and talk with the
user in their own language. **Do not write code of the app in this step.**

## `docs/architecture.cjson`

```json
{
  "name": "Online store",
  "summary": "Customers order from the phone; the store sees the day's orders.",
  "cards": [
    {
      "id": "web", "kind": "web", "name": "Web app", "x": 0, "y": 0, "place": "server",
      "spec": { "language": "TypeScript", "framework": "Next.js", "architecture": "MVC", "tests": ["Unit", "E2E"] },
      "suggested": ["framework"],
      "notes": "## Endpoints\n\n| Method | Path | Does | Errors |\n|---|---|---|---|\n| POST | /orders | places an order | 409 when out of stock |"
    },
    {
      "id": "database", "kind": "database", "name": "Database", "x": 320, "y": 0, "place": "server",
      "spec": { "engine": "MySQL" }, "suggested": [],
      "notes": "## Tables\n\n**orders**: id, product_id → products, quantity, created_at, status\n\nThe stock of a product never goes below zero."
    }
  ],
  "links": [{ "from": "web", "to": "database", "label": "reads and writes orders" }],
  "places": [{ "id": "server", "name": "Server", "spec": { "containers": "Docker" }, "suggested": [], "notes": "" }]
}
```

- **`kind` and its `spec` fields.** For all the options, run `node architecture.cjs options`, the file beside this guide. Prefer an option's exact text; another text is fine, except in lists (`tests`, `environments`).
- **Who decided.** What the user said goes in `spec` as they said it. What you chose goes in `spec` **and** its field name in
  `suggested`, so that they can see it is yours. Suggest only what follows from the request. Leave out a field that would really
  change the project (hosting, how the database scales, sign-in) and that the user did not mention: the page asks them.
- **Never remove a user's decision.** When the file exists, change only what was asked, and keep ids, positions and notes.
- **`notes`** is the depth, in Markdown. In a web app or API: each endpoint with what it takes, returns and its errors. In a database:
  tables, fields, relations, indexes and the rules it keeps. In a worker: each job. In an outside service: what is sent to it.
  This is the SPEC of the part. Two more fields, in Markdown too, only when the user asks for them: `prd` (what the part is for) and
  `rules` (what every agent must follow when it writes that part). Those words are the user's: never drop or reword them.
- **Few cards.** Only the parts this app needs, usually 2 to 6. No queue, cache or worker without a reason written in its notes.
- **Position.** `x` and `y` are the top left corner, in multiples of 20. A card is 200 × 80: leave 120 between columns and 100
  between rows. The main path goes from left to right.
- **`places`** are where things run. An outside service has none.
- One link for each pair of cards, `from` the one that calls. The label says what passes, up to 60 letters.

For a project that already has code, draw what the code does, not what it should do. Nothing goes in `suggested` then.

## `docs/screens.json`

Only when the user asks for screens. **Read `screens.md`, beside this guide, first**: it describes the format. Two differences: write the
JSON in this file, without making a link; and give each screen a short `id` of its own (`"id": "checkout"`). When the file
exists, or an older `docs/telas.json`, keep using it and change only what was asked: the user may have moved things in the studio.

## Check

Run `node architecture.cjs check <project folder>` (`bun` runs it too) and fix until it says "All ok.". It also writes
`docs/architecture.generated.md`, which you never edit. Then answer in up to five lines: what you drew, what you suggested, and the
most important thing left to decide.

When you build a screen, `node architecture.cjs screen <project folder> <id>` describes it as the user left it in the studio.
