"""Unit tests that need no model: chunking, fusion, the FTS query, the eval rule and the store.

Run: python -m unittest discover -s python/knowledge/tests
"""

from __future__ import annotations

import sqlite3
import tempfile
import threading
import unittest
from pathlib import Path

from unittest import mock

import numpy as np

from phx_knowledge import config, extract, index, snapshot, store, tuning
from phx_knowledge.chunk import chunk_pages
from phx_knowledge.evaluate import is_right
from phx_knowledge.extract import clean, pretty_name
from phx_knowledge.search import Searcher, fts_query, rrf


class ChunkTest(unittest.TestCase):
    def test_chunks_overlap_and_cross_pages(self):
        pages = [" ".join(f"a{i}" for i in range(10)), " ".join(f"b{i}" for i in range(10))]
        chunks = chunk_pages(pages, size=8, overlap=3)
        self.assertEqual(chunks[0].text.split()[:2], ["a0", "a1"])
        self.assertEqual((chunks[0].page, chunks[0].page_end), (1, 1))
        # the second chunk starts 5 words later and runs into page 2
        self.assertEqual(chunks[1].text.split()[0], "a5")
        self.assertEqual((chunks[1].page, chunks[1].page_end), (1, 2))
        # every word is in some chunk
        words = {w for c in chunks for w in c.text.split()}
        self.assertEqual(words, set(" ".join(pages).split()))

    def test_short_tail_is_not_repeated(self):
        chunks = chunk_pages([" ".join(str(i) for i in range(10))], size=8, overlap=3)
        self.assertEqual(len(chunks), 2)
        self.assertEqual(chunks[-1].text.split()[-1], "9")

    def test_empty(self):
        self.assertEqual(chunk_pages(["", "  "]), [])

    def test_overlap_must_be_smaller(self):
        with self.assertRaises(ValueError):
            chunk_pages(["a b c"], size=3, overlap=3)


class TextTest(unittest.TestCase):
    def test_clean_joins_hyphenated_words(self):
        self.assertEqual(clean("consis-\ntency\r\n\n\n\nnext"), "consistency\n\nnext")

    def test_pretty_name(self):
        self.assertEqual(pretty_name(Path("designing-data_intensive.pdf")), "Designing Data Intensive")


class FusionTest(unittest.TestCase):
    def test_rrf_rewards_agreement(self):
        # 3 is second in both lists: it beats 1 and 2, each first in only one
        self.assertEqual(rrf([1, 3, 4], [2, 3, 5])[0], 3)

    def test_fts_query_quotes_words_and_drops_short_ones(self):
        self.assertEqual(fts_query('write "skew" OR a NEAR(x)'), '"near" OR "skew" OR "write"')
        self.assertEqual(fts_query("a b"), "")


class EvalRuleTest(unittest.TestCase):
    def test_right_book_within_one_page(self):
        q = {"book": "ddia", "pages": [100]}
        self.assertTrue(is_right(q, "ddia", 99, 99))
        self.assertTrue(is_right(q, "ddia", 98, 101))
        self.assertFalse(is_right(q, "ddia", 103, 104))
        self.assertFalse(is_right(q, "other", 100, 100))


class StoreTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.db = store.connect(Path(self.tmp.name) / "i.sqlite")
        cur = self.db.execute("INSERT INTO docs(slug, path, title, sha, pages) VALUES ('ddia', '/x/ddia.pdf', 'Designing Data', 's', 2)")
        doc = cur.lastrowid
        self.db.executemany("INSERT INTO pages(doc_id, page, text) VALUES (?, ?, ?)", [(doc, 1, "first page"), (doc, 2, "second page")])
        self.db.executemany(
            "INSERT INTO chunks(doc_id, page, page_end, text) VALUES (?, ?, ?, ?)",
            [(doc, 1, 1, "write skew happens when two transactions read"), (doc, 2, 2, "replication lag and stale reads")],
        )
        self.db.commit()

    def tearDown(self):
        self.db.close()
        self.tmp.cleanup()

    def test_lexical_search_and_pages(self):
        s = Searcher(self.db)
        ids = s.lexical("replication", None)
        row = self.db.execute("SELECT page FROM chunks WHERE id = ?", (ids[0],)).fetchone()
        self.assertEqual(row["page"], 2)
        doc, rows = s.pages("ddia", 1, 5)
        self.assertEqual(doc["title"], "Designing Data")
        self.assertEqual([r["page"] for r in rows], [1, 2])

    def test_deleting_chunks_updates_the_fts_index(self):
        self.db.execute("DELETE FROM chunks WHERE page = 2")
        self.assertEqual(Searcher(self.db).lexical("replication", None), [])

    def test_meta(self):
        store.set_meta(self.db, "k", "v1")
        store.set_meta(self.db, "k", "v2")
        self.assertEqual(store.get_meta(self.db, "k"), "v2")



def _index_with(path: Path, books: list[tuple[str, str]]) -> None:
    db = store.connect(path)
    for slug, sha in books:
        doc = db.execute(
            "INSERT INTO docs(slug, path, title, sha, pages) VALUES (?, ?, ?, ?, 1)", (slug, f"/old/{slug}.pdf", slug, sha)
        ).lastrowid
        db.execute("INSERT INTO pages(doc_id, page, text) VALUES (?, 1, 'text')", (doc,))
    db.commit()
    db.close()


class SnapshotTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.gz = self.dir / "index.sqlite.gz"

    def tearDown(self):
        self.tmp.cleanup()

    def test_new_machine_gets_the_snapshot(self):
        _index_with(self.dir / "a.sqlite", [("ddia", "s1"), ("ts", "s2")])
        snapshot.export(self.dir / "a.sqlite", self.gz)
        local = self.dir / "cache" / "index.sqlite"
        self.assertTrue(snapshot.restore(self.gz, local))
        self.assertEqual(snapshot._books(local), {("ddia", "s1"), ("ts", "s2")})

    def test_same_index_same_bytes(self):
        _index_with(self.dir / "a.sqlite", [("ddia", "s1")])
        snapshot.export(self.dir / "a.sqlite", self.gz)
        first = self.gz.read_bytes()
        snapshot.export(self.dir / "a.sqlite", self.gz)
        self.assertEqual(self.gz.read_bytes(), first)

    def test_local_books_are_never_thrown_away(self):
        _index_with(self.dir / "a.sqlite", [("ddia", "s1")])
        snapshot.export(self.dir / "a.sqlite", self.gz)
        _index_with(self.dir / "b.sqlite", [("ddia", "s1"), ("mine", "s9")])
        self.assertFalse(snapshot.restore(self.gz, self.dir / "b.sqlite"))
        self.assertEqual(snapshot._books(self.dir / "b.sqlite"), {("ddia", "s1"), ("mine", "s9")})

    def test_up_to_date_index_is_left_alone(self):
        _index_with(self.dir / "a.sqlite", [("ddia", "s1")])
        snapshot.export(self.dir / "a.sqlite", self.gz)
        self.assertFalse(snapshot.restore(self.gz, self.dir / "a.sqlite"))

    def test_index_from_another_path_is_reused(self):
        # the snapshot stored /old/ddia.pdf; here the same book sits elsewhere: no re-embedding
        _index_with(self.dir / "a.sqlite", [("ddia", "s1"), ("gone", "s3")])
        db = store.connect(self.dir / "a.sqlite")
        store.set_meta(db, "embed_model", config.EMBED_MODEL)
        here = self.dir / "library" / "ddia.pdf"
        with (
            mock.patch.object(index, "source_files", return_value=[(here, {})]),
            mock.patch.object(index, "file_sha", return_value="s1"),
            mock.patch.object(index, "index_file", side_effect=AssertionError("re-embedded")),
        ):
            stats = index.update(db, log=lambda _: None)
        self.assertEqual((stats["skipped"], stats["removed"]), (1, 1))
        self.assertEqual(db.execute("SELECT path FROM docs WHERE slug = 'ddia'").fetchone()["path"], str(here))
        db.close()


class TuningTest(unittest.TestCase):
    """The version chosen in the lab of phx-web: absent or broken, the search stays the original."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "tuning.npz"
        for name, value in (("PATH", self.path), ("_seen", (None, tuning.ORIGINAL))):
            patch = mock.patch.object(tuning, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def test_no_file_or_a_broken_one_is_the_original(self):
        self.assertIs(tuning.active(), tuning.ORIGINAL)
        self.path.write_bytes(b"not a version")
        self.assertIs(tuning.active(), tuning.ORIGINAL)

    def test_another_model_is_ignored(self):
        np.savez(self.path, model="other", weight=0.9)
        self.assertIs(tuning.active(), tuning.ORIGINAL)

    def test_follows_the_file(self):
        np.savez(self.path, model=config.EMBED_MODEL, weight=0.7, up=np.array([[0.0, 1.0]]), down=np.array([[1.0], [0.0]]))
        self.assertEqual(tuning.active().weight, 0.7)
        np.testing.assert_allclose(tuning.active().query(np.array([1.0, 0.0])), [2**-0.5, 2**-0.5])
        self.path.unlink()
        self.assertIs(tuning.active(), tuning.ORIGINAL)

    def test_equal_weights_change_nothing(self):
        a, b = [3, 1, 2], [2, 9, 3]
        self.assertEqual(rrf(a, b, weights=(0.5, 0.5)), rrf(a, b))
        self.assertEqual(rrf(a, b, weights=(0.0, 1.0))[0], 2)


class ThreadTest(unittest.TestCase):
    def test_connection_works_from_another_thread(self):
        with tempfile.TemporaryDirectory() as tmp:
            s = Searcher(store.connect(Path(tmp) / "index.sqlite"))
            out: list = []
            t = threading.Thread(target=lambda: out.append(s.books()))
            t.start()
            t.join()
            s.db.close()
            self.assertEqual(out, [[]])


class SourceFiles(unittest.TestCase):
    def test_a_library_inside_a_hidden_folder_is_read_but_not_what_is_hidden_in_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            library = Path(tmp) / ".local" / "library"
            (library / ".trash").mkdir(parents=True)
            for name in ("book.md", ".trash/old.md"):
                (library / name).write_text("# x", encoding="utf-8")
            with mock.patch.object(extract.config, "LIBRARY", library), mock.patch.object(extract.config, "EXTRA_DIRS", []):
                self.assertEqual([p.name for p, _ in extract.source_files()], ["book.md"])


if __name__ == "__main__":
    unittest.main()
