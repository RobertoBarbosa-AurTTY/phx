//! The mouse: clicks run what is under them, the wheel scrolls it, and dragging in the chat selects and copies.
use crate::app::App;
use crate::icons::I;
use crate::overlays::{self, HistoryTab, Own, requests_scroll, tickets_scroll};
use crate::screen::CHAT_TOP;
use crate::view::logs::printed;
use crate::view::select::{Point, Selection};
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

/// Lines of one turn of the wheel.
const WHEEL: isize = 3;

impl App {
    pub fn mouse(&mut self, e: MouseEvent) {
        if self.lock.is_some() {
            return;
        }
        let (x, y) = (usize::from(e.column), usize::from(e.row));
        let s = &self.screen;
        let point = Point {
            row: s.start + y.saturating_sub(CHAT_TOP).min(s.chat_h.saturating_sub(1)),
            col: x.saturating_sub(s.chat_x).min(s.chat_cols.saturating_sub(1)),
        };
        match e.kind {
            MouseEventKind::ScrollUp => self.wheel(x, y, -1),
            MouseEventKind::ScrollDown => self.wheel(x, y, 1),
            MouseEventKind::Drag(MouseButton::Left) => {
                self.selection = self.anchor.map(|from| Selection { from, to: point });
            }
            MouseEventKind::Up(MouseButton::Left) => {
                let text = self.selection.filter(|_| self.anchor.take().is_some());
                let text = text.map(|sel| sel.text(|i| self.screen.line(i))).unwrap_or_default();
                if !text.is_empty() {
                    self.engine.notice(format!("{} copied: {} line(s)", I.copy, text.lines().count()), false);
                    self.copy(text);
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let covered = self.own.is_some() || self.state.overlay.is_some();
                let in_chat = !covered && x >= s.chat_x && (CHAT_TOP..CHAT_TOP + s.chat_h).contains(&y);
                self.anchor = in_chat.then_some(point);
                self.selection = None;
                self.click(x, y);
            }
            _ => {}
        }
    }

    fn click(&mut self, x: usize, y: usize) {
        if overlays::is_plain(self.own.as_ref(), self.state.overlay.as_ref()) {
            return self.close();
        }
        let Some((action, from)) = self.screen.hit(x, y) else {
            // Outside a box closes it, but nothing being written is lost that way, nor the book.
            let writing = self.file.is_some() || self.own.as_ref().is_some_and(Own::is_page);
            if !writing && (self.own.is_some() || self.state.overlay.is_some()) {
                self.close();
            }
            return;
        };
        let place = action.strip_prefix("ce:").and_then(|rest| {
            let mut parts = rest.split(':');
            let kind = parts.next()?;
            let line: usize = parts.next()?.parse().ok()?;
            Some((line, if kind == "eol" { usize::MAX } else { parts.next()?.parse::<usize>().ok()? + x - from }))
        });
        match (place, self.code()) {
            (Some((line, column)), Some(code)) => code.click(line, column),
            _ => self.act(&action),
        }
    }

    fn wheel(&mut self, x: usize, y: usize, by: isize) {
        let height = self.screen.chat_h;
        let lines = by * WHEEL;
        let entries = self.entries().len();
        let layout = self.layout_of_book();
        match &mut self.own {
            Some(Own::Palette { .. }) => {
                return self.index = self.index.saturating_add_signed(by).min(entries.saturating_sub(1));
            }
            Some(Own::History { day, tab: HistoryTab::Requests, scroll }) => {
                return *scroll = scroll.saturating_add_signed(-lines).min(requests_scroll(day, height).0);
            }
            Some(Own::History { scroll, .. }) => {
                return *scroll = scroll.saturating_add_signed(lines).min(tickets_scroll(&self.tickets, height).0);
            }
            Some(Own::Reader(reader)) => {
                match &mut reader.open {
                    Some(open) => {
                        let max = open.max_scroll(&layout);
                        open.scroll = open.scroll.min(max).saturating_add_signed(lines).min(max);
                    }
                    None => self.index = self.index.saturating_add_signed(by).min(self.books.len().saturating_sub(1)),
                }
                return;
            }
            Some(_) => return,
            None => {}
        }
        if let Some(file) = &mut self.file {
            for _ in 0..WHEEL {
                if by < 0 {
                    file.editor.up()
                } else {
                    file.editor.down()
                };
            }
            return;
        }
        if self.state.overlay.is_some() {
            return;
        }
        let s = &self.screen;
        let logs = CHAT_TOP + s.chat_h;
        if s.logs_h > 0 && x >= s.chat_x && (logs..logs + s.logs_h).contains(&y) {
            let shown = printed(&self.state.lines, self.logs.errors_only).len();
            let max = shown.saturating_sub(s.logs_h - 1);
            match &mut self.logs.detail {
                Some(detail) => detail.scroll = detail.scroll.saturating_add_signed(lines),
                None => self.logs.scroll = self.logs.scroll.saturating_add_signed(-lines).min(max),
            }
        } else if x >= s.chat_x {
            self.scroll = self.scroll.saturating_add_signed(-lines).min(s.max_scroll);
        }
    }
}
