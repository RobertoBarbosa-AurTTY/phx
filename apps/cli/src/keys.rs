//! What each key does. First who is over the chat, then the code being edited, the shortcuts, a request for permission,
//! and last the pane in use.
use crate::app::{App, Focus};
use crate::clipboard;
use crate::editor::Editor;
use crate::overlays::learning::{PANELS, Panel};
use crate::overlays::{self, HistoryTab, Own, reader, requests_scroll, tickets_scroll};
use crate::view::code::Code;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use phx_domain::state::Block;
use phx_engine::wire::{Ask, Choice, FileDo, Overlay, TicketTo};

fn ctrl(key: &KeyEvent) -> Option<char> {
    match key.code {
        KeyCode::Char(c) if key.modifiers.contains(KeyModifiers::CONTROL) => Some(c.to_ascii_lowercase()),
        _ => None,
    }
}

/// A letter typed, and not a shortcut.
fn letter(key: &KeyEvent) -> Option<char> {
    match key.code {
        KeyCode::Char(c) if !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) => Some(c),
        _ => None,
    }
}

fn is_tab(key: &KeyEvent) -> bool {
    key.code == KeyCode::Tab
}

/// Up is -1 and down is 1, by the arrows or by `k` and `j`.
fn step(key: &KeyEvent) -> Option<isize> {
    match (key.code, letter(key)) {
        (KeyCode::Up, _) | (_, Some('k')) => Some(-1),
        (KeyCode::Down, _) | (_, Some('j')) => Some(1),
        _ => None,
    }
}

/// The keys of any text. False for one that does nothing in it.
fn edit(e: &mut Editor, key: &KeyEvent, lines: bool) -> bool {
    let new_line = key.code == KeyCode::Enter && key.modifiers.intersects(KeyModifiers::SHIFT | KeyModifiers::ALT);
    match (key.code, ctrl(key)) {
        _ if lines && (new_line || ctrl(key) == Some('j')) => e.insert("\n"),
        (KeyCode::Backspace, _) => e.backspace(),
        (KeyCode::Delete, _) => e.delete(),
        (KeyCode::Left, _) => e.left(),
        (KeyCode::Right, _) => e.right(),
        (KeyCode::Up, _) if lines => drop(e.up()),
        (KeyCode::Down, _) if lines => drop(e.down()),
        (KeyCode::Home, _) | (_, Some('a')) => e.home(),
        (KeyCode::End, _) | (_, Some('e')) => e.end(),
        (_, Some('w')) => e.delete_word(),
        (_, Some('u')) => e.delete_to_line_start(),
        _ => match letter(key) {
            Some(c) => e.insert(c.encode_utf8(&mut [0; 4])),
            None => return false,
        },
    }
    true
}

fn edit_code(code: &mut Code, key: &KeyEvent) {
    match key.code {
        KeyCode::Enter => code.new_line(),
        KeyCode::Tab => code.editor.insert("  "),
        KeyCode::BackTab => code.dedent(),
        _ => drop(edit(&mut code.editor, key, true)),
    }
}

fn plain(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

impl App {
    pub fn pasted(&mut self, text: &str) {
        let text = plain(text);
        if self.lock.is_some() {
            return;
        }
        if let Some(code) = self.code() {
            code.editor.insert(&text);
            self.follow_cursor = true;
            return;
        }
        match (&mut self.own, &self.state.overlay) {
            (Some(Own::Palette { query }), _) => {
                query.push_str(&text.replace('\n', " "));
                self.query_changed();
            }
            (Some(_), _) => {}
            (_, Some(Overlay::Prompt { .. })) => self.answer.insert(text.replace('\n', "").trim()),
            (_, Some(_)) => {}
            _ if self.state.tab.permission.is_some() => {}
            _ => self.paste(&text),
        }
    }

    /// The text of the clipboard, as if it was pasted here.
    fn paste_text(&self) {
        self.after(clipboard::text(), |app, text| app.pasted(&text.unwrap_or_default()));
    }

    pub fn key(&mut self, key: KeyEvent) {
        let shortcut = ctrl(&key);
        if self.lock.is_some() {
            // Behind the curtain it is only possible to stop the answer, or to leave.
            match shortcut {
                Some('c') if self.working() => self.interrupt(),
                Some('c' | 'q') => self.quit = true,
                _ => {}
            }
            return;
        }
        self.selection = None;
        match shortcut {
            Some('q') => return self.quit = true,
            Some('c') if self.working() => return self.interrupt(),
            Some('c') if !self.compose().editor.value.is_empty() => {
                self.compose_mut().editor = Editor::default();
                return self.typed();
            }
            Some('c') => return self.quit = true,
            _ => {}
        }
        if key.code == KeyCode::F(1) {
            return if self.own == Some(Own::Help) { self.own = None } else { self.open(Own::Help) };
        }
        if self.own.is_some() {
            return self.own_key(&key);
        }
        if self.state.overlay.is_some() {
            return self.overlay_key(&key);
        }
        if self.edit.is_some() && !matches!(key.code, KeyCode::PageUp | KeyCode::PageDown) {
            return self.edit_key(&key);
        }
        if self.shortcut(&key) {
            return;
        }
        if self.state.tab.permission.is_some() {
            return self.permission_key(&key);
        }
        if is_tab(&key) && !(self.focus == Focus::Input && !self.suggest.items.is_empty()) {
            return self.next_pane();
        }
        match self.focus {
            Focus::Input => self.input_key(&key),
            Focus::Sidebar => self.sidebar_key(&key),
            Focus::Chat => self.chat_key(&key),
            Focus::Logs => self.logs_key(&key),
        }
    }

    fn shortcut(&mut self, key: &KeyEvent) -> bool {
        let page = self.screen.chat_h.saturating_sub(3).max(1);
        let alt = match key.code {
            KeyCode::Char(c) if key.modifiers.contains(KeyModifiers::ALT) => Some(c.to_ascii_lowercase()),
            _ => None,
        };
        match (ctrl(key), alt, key.code) {
            (Some('k'), ..) => self.act("palette"),
            (Some('g'), ..) => self.act("agents"),
            (Some('p'), ..) => self.act("run:notes"),
            (Some('r'), ..) => self.act("run:update"),
            (Some('b'), ..) => self.act("sidebar"),
            (Some('t'), ..) => self.act("theme"),
            (Some('n'), ..) => self.act("conv:0"),
            (Some('d'), ..) => self.open_dashboard(),
            // Ctrl+backspace is the same byte in many terminals.
            (Some('h'), ..) => self.open_history(),
            (_, _, KeyCode::Backspace) if key.modifiers.contains(KeyModifiers::CONTROL) => self.open_history(),
            (Some('l'), ..) if self.state.logs.is_none() => self.act("run:logs"),
            (Some('l'), ..) => self.focus = if self.focus == Focus::Logs { Focus::Input } else { Focus::Logs },
            // Some terminals keep ctrl+v for themselves when the clipboard has a picture.
            (Some('v'), ..) | (_, Some('v'), _) if self.state.tab.permission.is_none() => self.paste_clipboard(),
            (_, Some(n @ '1'..='9'), _) => self.act(&format!("tab:{}", n as usize - '1' as usize)),
            (.., KeyCode::BackTab) => self.act("mode"),
            (.., KeyCode::PageUp) => self.scroll = (self.scroll + page).min(self.screen.max_scroll),
            (.., KeyCode::PageDown) => self.scroll = self.scroll.saturating_sub(page),
            _ => return false,
        }
        true
    }

    fn permission_key(&mut self, key: &KeyEvent) {
        match letter(key) {
            Some('y') => self.permit(Choice::Allow),
            Some('Y') => self.permit(Choice::Always),
            Some('n' | 'N') => self.permit(Choice::Deny),
            Some('e' | 'E') => self.act("perm:e"),
            _ if key.code == KeyCode::Esc => self.permit(Choice::Deny),
            _ if is_tab(key) => self.next_pane(),
            _ if self.focus == Focus::Chat => self.chat_key(key),
            _ if self.focus == Focus::Sidebar => self.sidebar_key(key),
            _ => {}
        }
    }

    fn next_pane(&mut self) {
        let shown = [
            (Focus::Input, true),
            (Focus::Sidebar, self.screen.sidebar > 0),
            (Focus::Chat, true),
            (Focus::Logs, self.state.logs.is_some()),
        ];
        let at = shown.iter().position(|(f, _)| *f == self.focus).unwrap_or(0);
        let next = shown.iter().cycle().skip(at + 1).find(|(_, there)| *there);
        self.focus = next.map_or(Focus::Input, |(f, _)| *f);
        // The arrows start from the last one.
        if self.focus == Focus::Chat
            && self.selected.is_none()
            && let Some((last, _)) = self.screen.chat.targets.last().cloned()
        {
            self.select(&last);
        }
    }

    fn sidebar_key(&mut self, key: &KeyEvent) {
        if let Some(id) = self.confirm.take() {
            if matches!(letter(key), Some('y' | 'Y')) {
                self.trash_conversation(&id);
            }
            return;
        }
        match key.code {
            KeyCode::Esc => self.focus = Focus::Input,
            KeyCode::Enter | KeyCode::Char('n') => self.act("conv:0"),
            _ => {}
        }
    }

    fn chat_key(&mut self, key: &KeyEvent) {
        let targets = &self.screen.chat.targets;
        let at = targets.iter().position(|(a, _)| self.selected.as_deref() == Some(a));
        if let Some(by) = step(key) {
            let to = match at {
                Some(at) => at.saturating_add_signed(by).min(targets.len() - 1),
                None => {
                    if by < 0 {
                        0
                    } else {
                        targets.len().saturating_sub(1)
                    }
                }
            };
            if let Some((action, _)) = targets.get(to).cloned() {
                self.select(&action);
            }
            return;
        }
        let selected = self.selected.clone();
        let message = selected.as_deref().and_then(|s| s.strip_prefix("msg:"));
        let mine = message.is_some_and(|id| matches!(self.state.block(id), Some(Block::User(b)) if b.uuid.is_some()));
        match (key.code, letter(key), &selected, message) {
            (KeyCode::Esc, ..) => self.focus = Focus::Input,
            (_, Some('r' | 'R'), _, Some(id)) => self.act(&format!("reply:{id}")),
            (_, Some('e' | 'E'), _, Some(id)) if mine => self.act(&format!("edit:{id}")),
            (KeyCode::Enter, _, Some(action), _) => self.act(action),
            (_, Some(' '), Some(action), None) => self.act(action),
            (KeyCode::Home, ..) | (_, Some('g'), ..) => self.scroll = self.screen.max_scroll,
            (KeyCode::End, ..) | (_, Some('G'), ..) => self.scroll = 0,
            // Whoever starts to write wants the box.
            (_, Some(c), ..) if !c.is_whitespace() => {
                self.focus = Focus::Input;
                self.compose_mut().editor.insert(&c.to_string());
                self.typed();
            }
            _ => {}
        }
    }

    fn logs_key(&mut self, key: &KeyEvent) {
        let page = self.screen.logs_h.saturating_sub(2) as isize;
        let by = match key.code {
            KeyCode::PageUp => Some(-page),
            KeyCode::PageDown => Some(page),
            _ => step(key),
        };
        if let Some(detail) = &mut self.logs.detail {
            match (by, key.code, letter(key)) {
                (Some(by), ..) => detail.scroll = detail.scroll.saturating_add_signed(by),
                (_, KeyCode::Esc, _) => self.logs.detail = None,
                (_, KeyCode::Enter, _) | (.., Some('i')) => self.investigate(),
                (.., Some('y')) => self.act("logs:copy"),
                _ => {}
            }
            return;
        }
        match (by, key.code, letter(key)) {
            (Some(by), ..) => self.move_in_logs(by),
            (_, KeyCode::Esc, _) => self.focus = Focus::Input,
            (.., Some('o')) => self.logs.selected.into_iter().for_each(|line| self.open_log(line)),
            (_, KeyCode::Enter, _) | (.., Some('i')) => self.investigate(),
            (.., Some('e')) => self.act("logs:errors"),
            (.., Some('c')) => self.act("logs:clear"),
            (.., Some('x')) => self.act("logs:close"),
            (_, KeyCode::End, _) | (.., Some('G')) => (self.logs.scroll, self.logs.selected) = (0, None),
            _ => {}
        }
    }

    fn input_key(&mut self, key: &KeyEvent) {
        let sends = key.code == KeyCode::Enter && !key.modifiers.intersects(KeyModifiers::SHIFT | KeyModifiers::ALT);
        if !self.suggest.items.is_empty() {
            let last = self.suggest.items.len() - 1;
            match key.code {
                KeyCode::Up => return self.suggest.index = self.suggest.index.saturating_sub(1),
                KeyCode::Down => return self.suggest.index = (self.suggest.index + 1).min(last),
                KeyCode::Tab => {
                    self.accept_suggestion();
                    return;
                }
                KeyCode::Enter if sends && self.use_suggestion() => return,
                KeyCode::Esc => return self.dismiss_suggestions(),
                _ => {}
            }
        }
        let empty = self.compose().editor.value.is_empty();
        match key.code {
            KeyCode::Esc if self.working() => self.esc_stops(),
            KeyCode::Esc if self.editing().is_some() => self.cancel_edit(),
            KeyCode::Esc if self.compose().reply.is_some() => self.compose_mut().reply = None,
            KeyCode::Esc => self.scroll = 0,
            KeyCode::Enter if sends => self.submit(),
            KeyCode::Backspace | KeyCode::Delete if empty && self.compose().reply.is_some() => {
                self.compose_mut().reply = None
            }
            KeyCode::Backspace | KeyCode::Delete if empty => drop(self.compose_mut().pictures.pop()),
            KeyCode::Up | KeyCode::Down if !self.compose().editor.value.contains('\n') => {
                self.recall(key.code == KeyCode::Up)
            }
            _ => {
                if edit(&mut self.compose_mut().editor, key, true) {
                    self.typed();
                }
            }
        }
    }

    fn edit_key(&mut self, key: &KeyEvent) {
        self.follow_cursor = true;
        match (key.code, ctrl(key)) {
            (KeyCode::Esc, _) => self.edit = None,
            (_, Some('s')) => self.save_edit(),
            (_, Some('v')) => self.paste_text(),
            _ => self.edit.iter_mut().for_each(|e| edit_code(&mut e.code, key)),
        }
    }

    // ---- what is over the chat

    /// Moves in a list with `len` entries.
    fn move_in_list(&mut self, by: isize, len: usize) {
        self.index = self.index.saturating_add_signed(by).min(len.saturating_sub(1));
    }

    fn own_key(&mut self, key: &KeyEvent) {
        if key.code == KeyCode::Esc || overlays::is_plain(self.own.as_ref(), None) {
            self.own = None;
            return;
        }
        let entries = self.entries().len();
        let height = self.screen.chat_h;
        match &mut self.own {
            Some(Own::Palette { query }) => {
                match (key.code, ctrl(key), letter(key)) {
                    (KeyCode::Up, ..) => return self.move_in_list(-1, entries),
                    (KeyCode::Down, ..) => return self.move_in_list(1, entries),
                    (KeyCode::Enter, ..) => return self.choose(),
                    (_, Some('k'), _) => return self.own = None,
                    (KeyCode::Backspace, ..) => drop(query.pop()),
                    (.., Some(c)) => query.push(c),
                    _ => return,
                }
                self.query_changed();
            }
            Some(Own::History { tab, .. }) if matches!(key.code, KeyCode::Tab | KeyCode::Left | KeyCode::Right) => {
                let to = if *tab == HistoryTab::Tickets { "requests" } else { "tickets" };
                self.act(&format!("histtab:{to}"));
            }
            Some(Own::History { day, tab, scroll }) => {
                // The requests are read from the end: there, going up is scrolling more.
                let requests = *tab == HistoryTab::Requests;
                let (max, page) =
                    if requests { requests_scroll(day, height) } else { tickets_scroll(&self.tickets, height) };
                let (max, page) = (max as isize, page as isize);
                let by = match key.code {
                    KeyCode::Up => 1,
                    KeyCode::Down => -1,
                    KeyCode::PageUp => page,
                    KeyCode::PageDown => -page,
                    KeyCode::Home => max,
                    KeyCode::End => -max,
                    _ => return self.own = None,
                };
                *scroll = scroll.saturating_add_signed(if requests { by } else { -by }).min(max as usize);
            }
            Some(Own::Source { .. }) if key.code == KeyCode::Enter || letter(key) == Some('@') => {
                self.act("srcmention")
            }
            Some(Own::Reader(_)) => self.reader_key(key),
            Some(Own::Learning(_)) => self.learning_key(key),
            _ => {}
        }
    }

    fn learning_key(&mut self, key: &KeyEvent) {
        let Some(Own::Learning(o)) = &mut self.own else { return };
        if letter(key) == Some('r') {
            return self.measure();
        }
        if std::mem::take(&mut o.confirm) {
            return;
        }
        match (key.code, letter(key)) {
            (KeyCode::Tab, _) => o.turn(true),
            (KeyCode::BackTab, _) => o.turn(false),
            (_, Some(n @ '1'..='3')) => o.panel = PANELS[n as usize - '1' as usize],
            (KeyCode::Left, _) | (_, Some('h')) => o.step(-1, 0),
            (KeyCode::Right, _) | (_, Some('l')) => o.step(1, 0),
            (_, Some('m')) => o.next_model(),
            (_, Some('n')) => o.next_miss(),
            (KeyCode::Enter, _) if o.panel == Panel::Map => self.open_place(),
            _ => step(key).into_iter().for_each(|by| o.step(0, by)),
        }
    }

    fn reader_key(&mut self, key: &KeyEvent) {
        let layout = self.layout_of_book();
        let (books, pages, half) = (self.books.len(), i64::from(layout.pages), (layout.room / 2).max(1));
        let Some(Own::Reader(reader)) = &mut self.own else { return };
        let Some(open) = &mut reader.open else {
            return match step(key) {
                Some(by) => self.move_in_list(by, books),
                None if key.code == KeyCode::Enter => self.choose(),
                None => {}
            };
        };
        let max = open.max_scroll(&layout);
        open.scroll = open.scroll.min(max);
        match (key.code, letter(key)) {
            (KeyCode::Left | KeyCode::PageUp, _) | (_, Some('h')) => drop(open.turn(-pages)),
            (KeyCode::Right | KeyCode::PageDown, _) | (_, Some('l' | ' ')) => drop(open.turn(pages)),
            // As if the book were one long text: past the end is the next page, before the start the end of the last.
            _ if step(key) == Some(-1) => {
                if open.scroll > 0 {
                    open.scroll -= 1;
                } else if open.turn(-pages) {
                    open.scroll = open.max_scroll(&layout);
                }
            }
            _ if step(key) == Some(1) => {
                if open.scroll < max {
                    open.scroll += 1;
                } else {
                    open.turn(pages);
                }
            }
            (_, Some('u')) => open.scroll = open.scroll.saturating_sub(half),
            (_, Some('d')) => open.scroll = (open.scroll + half).min(max),
            (KeyCode::Enter, _) | (_, Some('@' | 'm')) => self.act("readermention"),
            (_, Some('b')) => {
                self.index = self.books.iter().position(|b| b.slug == open.book.slug).unwrap_or(0);
                self.own = Some(Own::Reader(reader::Reader::default()));
            }
            _ => {}
        }
    }

    fn overlay_key(&mut self, key: &KeyEvent) {
        let Some(overlay) = &self.state.overlay else { return };
        let esc = key.code == KeyCode::Esc;
        let action = |id: String| Ask::Action { id };
        let index = self.index;
        let (len, ask) = match overlay {
            Overlay::File { note, busy, .. } => return self.file_key(key, *note, *busy),
            Overlay::Usage { .. } | Overlay::Report { .. } => return self.close(),
            _ if esc => return self.close(),
            Overlay::Prompt { .. } => {
                match (key.code, ctrl(key)) {
                    (KeyCode::Enter, _) => self.engine.tell(Ask::Answer { text: self.answer.value.clone() }),
                    (_, Some('v')) => self.paste_text(),
                    _ => drop(edit(&mut self.answer, key, false)),
                }
                return;
            }
            Overlay::Models => (self.state.app.models.len() + 1, None),
            Overlay::Agents => (
                self.agents.len() + 1,
                match (letter(key), ctrl(key)) {
                    (Some('n'), _) => Some(action("agentnew".into())),
                    (Some('e'), _) => Some(action(format!("agentedit:{index}"))),
                    (_, Some('g')) => Some(Ask::Close),
                    _ => None,
                },
            ),
            Overlay::Flows { list } => (
                list.len(),
                match letter(key) {
                    Some('n') => Some(action("flownew".into())),
                    Some('e') if index < list.len() => Some(action(format!("flowedit:{index}"))),
                    _ => None,
                },
            ),
            Overlay::Notes { list } => (
                list.len(),
                match (letter(key), ctrl(key)) {
                    (Some('n'), _) => Some(Ask::Note { index: -1 }),
                    (_, Some('p')) => Some(Ask::Close),
                    _ => None,
                },
            ),
            Overlay::Tickets { all } => {
                let len = overlays::shown_tickets(&self.tickets, *all).len();
                let act = match letter(key) {
                    _ if is_tab(key) => {
                        if *all {
                            "ticketfilter:0"
                        } else {
                            "ticketfilter:1"
                        }
                    }
                    Some('t') => {
                        if *all {
                            "ticketfilter:0"
                        } else {
                            "ticketfilter:1"
                        }
                    }
                    Some('n') => return self.engine.tell(Ask::Ticket { id: 0, to: TicketTo::New }),
                    Some('d') => "ticketset:done",
                    Some('c') => "ticketset:cancelled",
                    Some('r') => "ticketset:open",
                    Some('e') => "ticketedit",
                    _ => "",
                };
                if !act.is_empty() {
                    return self.act(act);
                }
                (len, None)
            }
        };
        match (ask, step(key)) {
            (Some(ask), _) => self.engine.tell(ask),
            (_, Some(by)) => self.move_in_list(by, len),
            _ if key.code == KeyCode::Enter => self.choose(),
            _ => {}
        }
    }

    fn file_key(&mut self, key: &KeyEvent, note: bool, busy: bool) {
        match (key.code, ctrl(key)) {
            (KeyCode::Esc, _) => {
                // A note is kept as it was left.
                if note && self.file.as_ref().is_some_and(Code::changed) {
                    self.save_file(FileDo::Save);
                }
                self.save_file(FileDo::Close);
            }
            (_, Some('s')) => self.save_file(FileDo::Save),
            (_, Some('r')) if note => self.save_file(FileDo::Fix),
            (_, Some('z')) if note => self.save_file(FileDo::Restore),
            (_, Some('v')) => self.paste_text(),
            // What Claude is correcting would be lost.
            _ if busy => {}
            _ => self.file.iter_mut().for_each(|f| edit_code(f, key)),
        }
    }
}
