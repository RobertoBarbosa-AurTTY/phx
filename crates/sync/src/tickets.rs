//! The ticket notes and their table. The uid is the key: the number is only what the user sees, and a new title renames
//! the note.
use crate::hash_of;
use crate::store::{Store, Ticket as Remote};
use chrono::{DateTime, Utc};
use phx_domain::tickets::{self as notes, Status, Ticket};
use std::collections::BTreeMap;
use std::path::Path;
use std::{fs, io};

pub fn row(t: &Ticket, content: String, machine: &str, updated_at: DateTime<Utc>) -> Remote {
    Remote {
        uid: t.uid.clone(),
        id: i32::try_from(t.id).unwrap_or(i32::MAX),
        project: t.project.clone(),
        title: t.title.clone(),
        status: t.status.name().into(),
        scope: t.scope.clone(),
        result: t.result.clone(),
        created: t.created.clone(),
        updated: t.updated.clone(),
        delivered: t.delivered.clone(),
        minutes: t.minutes.map(|m| i32::try_from(m).unwrap_or(i32::MAX)),
        content,
        machine: machine.into(),
        updated_at,
    }
}

fn ticket(r: &Remote) -> Ticket {
    Ticket {
        id: u32::try_from(r.id).unwrap_or(1),
        uid: r.uid.clone(),
        title: r.title.clone(),
        status: Status::parse(&r.status).unwrap_or_default(),
        project: r.project.clone(),
        created: r.created.clone(),
        updated: r.updated.clone(),
        delivered: r.delivered.clone(),
        minutes: r.minutes.map(Into::into),
        scope: r.scope.clone(),
        result: r.result.clone(),
        path: Default::default(),
    }
}

/// Whether the note here goes up; `None`: they are the same. Both changed: the later one, then the computer's name.
fn goes_up(content: &str, t: &Ticket, r: &Remote, base: Option<&String>, me: &str) -> Option<bool> {
    if content == r.content {
        return None;
    }
    if let Some(base) = base {
        let (mine, theirs) = (hash_of(content) != *base, hash_of(&r.content) != *base);
        if mine != theirs {
            return Some(mine);
        }
    }
    let (here, there) = (notes::parse_when(&t.updated), notes::parse_when(&r.updated));
    Some(if here == there { me >= r.machine.as_str() } else { here > there })
}

/// Writes a row as a note; gives it with the number and text it ended up with.
fn write(folder: &Path, r: &Remote) -> io::Result<(Ticket, String)> {
    let mut t = ticket(r);
    // Another ticket may have the same number and title: this one moves up.
    let taken = |t: &Ticket| {
        let path = folder.join(notes::name_of(t.id, &t.title));
        let there = fs::read_to_string(&path).ok().and_then(|text| notes::parse(&text, &path));
        there.is_some_and(|other| other.uid != t.uid)
    };
    while taken(&t) {
        t.id += 1;
    }
    let path = folder.join(notes::name_of(t.id, &t.title));
    let whole = notes::parse(&r.content, &path).is_some_and(|p| p.uid == t.uid && p.id == t.id);
    if whole {
        phx_base::files::write(&path, &r.content)?;
    } else {
        notes::save(folder, t.clone())?;
    }
    for old in notes::list(folder, None).into_iter().filter(|o| o.uid == t.uid && o.path != path) {
        fs::remove_file(old.path)?; // the title changed
    }
    let content = fs::read_to_string(&path)?;
    Ok((Ticket { path, ..t }, content))
}

/// (sent, received)
pub async fn sync(
    db: &impl Store,
    folder: &Path,
    me: &str,
    base: &mut BTreeMap<String, String>,
    now: DateTime<Utc>,
) -> anyhow::Result<(usize, usize)> {
    let (mut pushed, mut pulled) = (0, 0);
    let mut there: BTreeMap<String, Remote> = db.tickets().await?.into_iter().map(|r| (r.uid.clone(), r)).collect();
    let here: BTreeMap<String, Ticket> = notes::list(folder, None).into_iter().map(|t| (t.uid.clone(), t)).collect();
    for r in there.values_mut() {
        let up = match here.get(&r.uid) {
            Some(t) => goes_up(&fs::read_to_string(&t.path)?, t, r, base.get(&r.uid), me),
            None => Some(false),
        };
        if up != Some(false) {
            continue;
        }
        let (t, content) = write(folder, r)?;
        base.insert(r.uid.clone(), hash_of(&content));
        pulled += 1;
        if content != r.content {
            *r = row(&t, content, me, now);
            db.put_ticket(r.clone()).await?;
            pushed += 1;
        }
    }
    for mut t in notes::list(folder, None) {
        if t.uid == notes::legacy_uid(&t.path) {
            // It must not change on the way: the name of the note does.
            let old = t.path.clone();
            t = notes::save(folder, t)?;
            if t.path != old {
                fs::remove_file(old)?;
            }
        }
        let content = fs::read_to_string(&t.path)?;
        let up = there.get(&t.uid).is_none_or(|r| goes_up(&content, &t, r, base.get(&t.uid), me) == Some(true));
        if up {
            base.insert(t.uid.clone(), hash_of(&content));
            db.put_ticket(row(&t, content, me, now)).await?;
            pushed += 1;
        }
    }
    // Two computers took the same number while apart: on every one the smaller uid keeps it.
    let mut all = notes::list(folder, None);
    all.sort_by(|a, b| (a.id, &a.uid).cmp(&(b.id, &b.uid)));
    let twice: Vec<Ticket> = all.windows(2).filter(|w| w[0].id == w[1].id).map(|w| w[1].clone()).collect();
    for t in twice {
        let t = notes::renumber(folder, t)?;
        let content = fs::read_to_string(&t.path)?;
        base.insert(t.uid.clone(), hash_of(&content));
        db.put_ticket(row(&t, content, me, now)).await?;
        pushed += 1;
    }
    Ok((pushed, pulled))
}
