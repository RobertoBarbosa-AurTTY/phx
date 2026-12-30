"""The knowledge graph of the memory page: every subject of the books, and which ones talk about the same thing.

phx carries this file and runs it with the Python of the Knowledge Engine, which has numpy and pypdfium2. Read-only:
  knowledge_graph.py <index.sqlite> <evals.jsonl>   -> JSON on stdout (ui/src/lib/graph.ts)

- A node is an entry of a PDF's table of contents (book > chapter > section), or the book itself.
- "tree" links are the table of contents. "same" links join subjects whose text means the same
  (cosine of the embeddings phx already computed), with the words both share as the reason.
"""
import json
import re
import sqlite3
import sys
from collections import Counter

import numpy as np
import pypdfium2

ACROSS, WITHIN = 3, 2  # links each subject may ask for: to other books, inside its own
MIN_ACROSS, MIN_WITHIN = 0.3, 0.42
SKIP = re.compile(r"^(index|cover|copyright|table of contents|contents|colophon|about the authors?|dedication|title page|glossary|references|.*\btable of contents\b.*)$", re.I)
# Every book has these; their text is about the whole chapter, so they would link to everything.
GENERIC = re.compile(r"^(\d[\d.]*\s+)?(summary|conclusions?|introduction|preface|exercises|overview.*|foreword|acknowledg.*|chapter \d+|part .*|who should.*|how this book.*|target audience|how to contact.*|safari.*|conventions.*|using code.*|.*o.reilly.*|credits|background|further reading|appendix.*)$", re.I)
STOP = set("""a about above after again all also an and another any are as at be because been before being between both but by can cannot case chapter
code could did different do does doing don each either end even every example examples few figure first following for from function get getting given go had has have having here how however i if in instead into is it
its itself just know let like ll look make makes many may me might more most much must my need needs new no not note now of often on once one only or other others our out over own page part possible program really
result return returns same say second section see set several she should show shown simple simply since single so some something still such take than that the their them then there these they thing things this those
though three through thus to too true two type under until up us use used useful user uses using value values var very want was way ways we well were what when where whether which while who why will with within without work
works would write you your const false null undefined console log name number string object class method called call calls data they re ve isn doesn won didn able actually already always around back based become
below best better big certain common create creates created default define defined easy etc fact find good great help kind less long lot means mean multiple next nice point put quite rather right run seen
sense start state time try understand usually whole word words able add added""".split())

clean = lambda s: re.sub(r"\s+", " ", s.replace("\u00a0", " ").replace("\u2010\n", "").replace("\u2010 ", "")).strip()
plain = lambda s: re.sub(r"[^a-z0-9]+", " ", clean(s).lower()).strip()
bare = lambda s: re.sub(r"^((chapter|part|appendix)\s+[\divxlc]+\.?|[\d]+(\.\d+)*\.?)\s+(?=\S)", "", clean(s), flags=re.I)


def words(text):
    return [w for w in re.findall(r"[a-z][a-z0-9]{2,}", text.lower()) if w not in STOP]


def subjects(path):
    """(level, title, page) of the table of contents; pages from 1."""
    if not path.endswith(".pdf"):
        return []
    try:
        pdf = pypdfium2.PdfDocument(path)
        out = []
        for b in pdf.get_toc():
            dest = b.get_dest()
            if dest is not None and dest.get_index() is not None:
                out.append((b.level, clean(b.get_title()), dest.get_index() + 1))
        return out
    except Exception as error:  # a moved or broken file: the book stays, without its subjects
        print(f"{path}: {error}", file=sys.stderr)
        return []


def main(index, evals):
    db = sqlite3.connect(f"file:{index}?mode=ro", uri=True)
    try:
        last = [json.loads(l) for l in open(evals, encoding="utf-8") if l.strip()][-1]["questions"]
    except (OSError, IndexError, ValueError, KeyError):
        last = []

    nodes, tree, vectors, texts = [], [], [], []
    for doc, slug, path, title, pages in db.execute("SELECT id, slug, path, title, pages FROM docs ORDER BY pages DESC").fetchall():
        chunks = [(p, e, clean(t), np.frombuffer(v, np.float16).astype(np.float32)) for p, e, t, v in
                  db.execute("SELECT page, page_end, text, vec FROM chunks WHERE doc_id = ? AND vec IS NOT NULL ORDER BY id", (doc,))]
        asked = [q for q in last if q["book"] == slug]
        root = len(nodes)
        nodes.append({"title": title.split(":")[0], "book": root, "depth": 0, "from": 1, "to": pages, "text": "",
                      "tested": len(asked), "right": sum(q["ok"] for q in asked)})
        vectors.append(None)
        texts.append([])

        toc = [s for s in subjects(path) if not SKIP.match(s[1])]
        above = [(-1, root)]
        for i, (level, name, start) in enumerate(toc):
            while above[-1][0] >= level:
                above.pop()
            end = next((p for l, _, p in toc[i + 1:] if l <= level), pages)
            own = max(start, min(end, next((p for _, _, p in toc[i + 1:]), pages)))  # its text, before the next heading
            near = [c for c in chunks if c[0] <= own and c[1] >= start]
            key = plain(bare(name))
            exact = [c for c in near if key and key in plain(c[2])]
            use = exact or near
            text = ""
            if use:
                body = use[0][2]
                at = body.lower().find(bare(name).lower())
                text = body[at + len(bare(name)):] if at >= 0 else body
                text = text[:260].strip(" .:")
            here = [q for q in asked if any(start <= p <= end for p in q["pages"])]
            me = len(nodes)
            nodes.append({"title": bare(name) or name, "book": root, "depth": len(above), "from": start, "to": max(start, end), "text": text,
                          "tested": len(here), "right": sum(q["ok"] for q in here)})
            tree.append([above[-1][1], me])
            above.append((level, me))
            generic = not use or GENERIC.match(name) or GENERIC.match(bare(name))
            vectors.append(None if generic else np.mean([c[3] for c in use], axis=0))
            texts.append(words(" ".join(c[2] for c in use)))

    ids = [i for i, v in enumerate(vectors) if v is not None]
    same = []
    if len(ids) > 1:
        m = np.stack([vectors[i] for i in ids])
        book = np.array([nodes[i]["book"] for i in ids])
        page = np.array([nodes[i]["from"] for i in ids])
        for b in set(book.tolist()):  # what a whole book has in common (its voice, its theme) says nothing about a subject
            m[book == b] -= m[book == b].mean(axis=0)
        m /= np.linalg.norm(m, axis=1, keepdims=True) + 1e-9
        sim = m @ m.T
        other = book[:, None] != book[None, :]
        # Inside a book, neighbours share the same page and prove nothing: only what is far apart counts.
        far = (~other) & (np.abs(page[:, None] - page[None, :]) > 8)
        seen = Counter(w for t in texts for w in set(t))
        idf = {w: np.log(len(texts) / n) for w, n in seen.items() if n > 1}
        tf = [Counter(t) for t in texts]
        found = {}
        for allowed, limit, least in ((other, ACROSS, MIN_ACROSS), (far, WITHIN, MIN_WITHIN)):
            s = np.where(allowed, sim, -1)
            for a in range(len(ids)):
                for b in np.argsort(-s[a])[:limit]:
                    if s[a, b] >= least:
                        found[tuple(sorted((ids[a], ids[int(b)])))] = float(s[a, b])
        for (a, b), score in found.items():
            both = tf[a].keys() & tf[b].keys()
            top = sorted(both, key=lambda w: -(min(tf[a][w], 6) * min(tf[b][w], 6)) ** 0.5 * idf.get(w, 0))[:5]
            same.append([a, b, round(score, 3), top])
    json.dump({"nodes": nodes, "tree": tree, "same": same}, sys.stdout, ensure_ascii=False)


main(*sys.argv[1:3])
