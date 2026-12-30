//! The books, cut in stretches of pages, and which stretches of different books are about the same thing.
use half::f16;
use phx_pages::library;
use rusqlite::{Connection, OpenFlags};

const MAX_SECTIONS: u32 = 84;
const LINKS_PER_PAIR: usize = 6;
/// A leaflet of a few pages is about everything at once: it would be the closest to every book.
const MIN_TO_LINK: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub from: u32,
    pub to: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapBook {
    pub slug: String,
    pub title: String,
    pub sections: Vec<Section>,
}

/// Two stretches about the same thing: book and section of each.
pub type MapLink = [(usize, usize); 2];

pub fn sections(pages: u32) -> Vec<Section> {
    let n = pages.div_ceil(6).clamp(1, MAX_SECTIONS);
    (0..n).map(|i| Section { from: i * pages / n + 1, to: (i + 1) * pages / n }).collect()
}

/// The mean of what each section is about, one unit long; None for one without text.
fn subjects(db: &Connection, doc: i64, sections: &[Section]) -> rusqlite::Result<Vec<Option<Vec<f32>>>> {
    let mut sums: Vec<Option<Vec<f32>>> = vec![None; sections.len()];
    let mut ask = db.prepare("SELECT page, vec FROM chunks WHERE doc_id = ? AND vec IS NOT NULL")?;
    let mut rows = ask.query([doc])?;
    while let Some(row) = rows.next()? {
        let page: u32 = row.get(0)?;
        let Some(at) = sections.iter().position(|s| page <= s.to) else { continue };
        let vector = row.get_ref(1)?.as_blob()?.as_chunks().0.iter().map(|b| f16::from_le_bytes(*b).to_f32());
        match &mut sums[at] {
            Some(sum) => sum.iter_mut().zip(vector).for_each(|(s, v)| *s += v),
            none => *none = Some(vector.collect()),
        }
    }
    for sum in sums.iter_mut().flatten() {
        let length = sum.iter().map(|v| v * v).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
        sum.iter_mut().for_each(|v| *v /= length);
    }
    Ok(sums)
}

/// The books, the longest first.
pub fn read() -> rusqlite::Result<(Vec<MapBook>, Vec<MapLink>)> {
    let db = Connection::open_with_flags(library::index(), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut ask = db.prepare("SELECT id, slug, title, pages FROM docs ORDER BY pages DESC")?;
    let read = ask.query_map([], |r| {
        Ok((r.get::<_, i64>(0)?, MapBook { slug: r.get(1)?, title: r.get(2)?, sections: sections(r.get(3)?) }))
    })?;
    let (ids, books): (Vec<i64>, Vec<MapBook>) = read.collect::<Result<Vec<_>, _>>()?.into_iter().unzip();
    let about: Vec<_> =
        ids.iter().zip(&books).map(|(id, b)| subjects(&db, *id, &b.sections)).collect::<Result<_, _>>()?;
    let mut links = vec![];
    for a in 0..books.len() {
        for b in a + 1..books.len() {
            if about[a].len().min(about[b].len()) < MIN_TO_LINK {
                continue;
            }
            let mut pairs: Vec<(f32, MapLink)> = vec![];
            for (i, x) in about[a].iter().enumerate().filter_map(|(i, x)| Some((i, x.as_ref()?))) {
                for (j, y) in about[b].iter().enumerate().filter_map(|(j, y)| Some((j, y.as_ref()?))) {
                    pairs.push((x.iter().zip(y).map(|(x, y)| x * y).sum(), [(a, i), (b, j)]));
                }
            }
            pairs.sort_by(|x, y| y.0.total_cmp(&x.0));
            links.extend(pairs.into_iter().take(LINKS_PER_PAIR).map(|(_, link)| link));
        }
    }
    Ok((books, links))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_is_cut_in_even_stretches_without_gaps() {
        for pages in [1, 7, 30, 800] {
            let all = sections(pages);
            assert!(all.len() <= 84 && all[0].from == 1 && all[all.len() - 1].to == pages);
            assert!(all.windows(2).all(|w| w[1].from == w[0].to + 1));
        }
    }
}
