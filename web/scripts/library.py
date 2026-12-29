"""A book of the library, for the web reader. Run by src/lib/read-library.ts with phx's own Python (knowledge/.venv).

  library.py toc <pdf>                   -> [[depth, title, page], ...] as JSON
  library.py page <pdf> <page> <width>   -> that page as a WebP image
  library.py info <pdf>                  -> {title, author, pages} as JSON
  library.py text <pdf> <page>           -> the text of that page
"""
import io
import json
import re
import sys

import pypdfium2


def toc(pdf):
    out = []
    for b in pdf.get_toc():
        dest = b.get_dest()
        title = re.sub(r"\s+", " ", b.get_title().replace("\u00a0", " ")).strip()
        if title and dest is not None and dest.get_index() is not None:
            out.append([b.level, title, dest.get_index() + 1])
    return out


def page(pdf, number, width):
    p = pdf[number - 1]
    image = p.render(scale=width / p.get_width()).to_pil().convert("RGB")
    out = io.BytesIO()
    image.save(out, "WEBP", quality=82, method=2)
    return out.getvalue()


what, path, *rest = sys.argv[1:]
pdf = pypdfium2.PdfDocument(path)
if what == "toc":
    json.dump(toc(pdf), sys.stdout, ensure_ascii=False)
elif what == "info":
    meta = pdf.get_metadata_dict()
    json.dump({"title": meta.get("Title", ""), "author": meta.get("Author", ""), "pages": len(pdf)}, sys.stdout, ensure_ascii=False)
elif what == "text":
    sys.stdout.write(pdf[int(rest[0]) - 1].get_textpage().get_text_range())
else:
    sys.stdout.buffer.write(page(pdf, int(rest[0]), int(rest[1])))
