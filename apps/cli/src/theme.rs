//! The colours. The names are those saved in the settings.
use ratatui::style::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    pub bg: Color,
    pub panel: Color,
    pub selected: Color,
    pub line: Color,
    pub accent: Color,
    pub dim: Color,
    pub text: Color,
    pub white: Color,
    pub green: Color,
    pub blue: Color,
    pub yellow: Color,
    pub purple: Color,
    pub red: Color,
    pub tool_bg: Color,
    pub code_bg: Color,
    pub del_bg: Color,
    pub add_bg: Color,
    pub warn_bg: Color,
    pub status_bg: Color,
    pub bubble_user: Color,
    pub bubble_claude: Color,
}

const fn hex(rgb: u32) -> Color {
    Color::Rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// The first is the default one.
pub const THEMES: [Theme; 3] = [
    Theme {
        name: "onyx",
        bg: hex(0x0f1117),
        panel: hex(0x151821),
        selected: hex(0x232736),
        line: hex(0x2a2f3d),
        accent: hex(0xd97757),
        dim: hex(0x6b7280),
        text: hex(0xd1d5db),
        white: hex(0xf3f4f6),
        green: hex(0x7fbf7f),
        blue: hex(0x7aa2f7),
        yellow: hex(0xe0af68),
        purple: hex(0xbb9af7),
        red: hex(0xf7768e),
        tool_bg: hex(0x21252f),
        code_bg: hex(0x0b0d12),
        del_bg: hex(0x3b1f24),
        add_bg: hex(0x1f3b2a),
        warn_bg: hex(0x2a2215),
        status_bg: hex(0x1b1e28),
        bubble_user: hex(0x273248),
        bubble_claude: hex(0x161922),
    },
    Theme {
        name: "tokyo",
        bg: hex(0x1a1b26),
        panel: hex(0x16161e),
        selected: hex(0x292e42),
        line: hex(0x3b4261),
        accent: hex(0x7aa2f7),
        dim: hex(0x565f89),
        text: hex(0xc0caf5),
        white: hex(0xe5e9f0),
        green: hex(0x9ece6a),
        blue: hex(0x7dcfff),
        yellow: hex(0xe0af68),
        purple: hex(0xbb9af7),
        red: hex(0xf7768e),
        tool_bg: hex(0x262b3f),
        code_bg: hex(0x13141c),
        del_bg: hex(0x3f2030),
        add_bg: hex(0x1e3a2c),
        warn_bg: hex(0x2e2a1c),
        status_bg: hex(0x16161e),
        bubble_user: hex(0x2d3f6b),
        bubble_claude: hex(0x1f2335),
    },
    Theme {
        name: "gruvbox",
        bg: hex(0x1d2021),
        panel: hex(0x282828),
        selected: hex(0x3c3836),
        line: hex(0x504945),
        accent: hex(0xfe8019),
        dim: hex(0x928374),
        text: hex(0xebdbb2),
        white: hex(0xfbf1c7),
        green: hex(0xb8bb26),
        blue: hex(0x83a598),
        yellow: hex(0xfabd2f),
        purple: hex(0xd3869b),
        red: hex(0xfb4934),
        tool_bg: hex(0x32302f),
        code_bg: hex(0x1a1a1a),
        del_bg: hex(0x4a2020),
        add_bg: hex(0x2b3a1e),
        warn_bg: hex(0x3a3020),
        status_bg: hex(0x282828),
        bubble_user: hex(0x45403d),
        bubble_claude: hex(0x282828),
    },
];

impl Theme {
    pub fn named(name: &str) -> Self {
        THEMES.into_iter().find(|t| t.name == name).unwrap_or(THEMES[0])
    }

    pub fn next(&self) -> &'static str {
        let at = THEMES.iter().position(|t| t.name == self.name).unwrap_or(0);
        THEMES[(at + 1) % THEMES.len()].name
    }

    /// The same, with the text quiet.
    pub fn dimmed(self) -> Self {
        Self { text: self.dim, white: self.dim, ..self }
    }

    /// Green, yellow or red, by how full something is.
    pub fn level(&self, share: f64) -> Color {
        if share >= 0.85 {
            self.red
        } else if share >= 0.6 {
            self.yellow
        } else {
            self.green
        }
    }
}

pub fn mix(a: Color, b: Color, share: f64) -> Color {
    let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (a, b) else { return a };
    let one = |a: u8, b: u8| (f64::from(a) * (1.0 - share) + f64::from(b) * share).round() as u8;
    Color::Rgb(one(r1, r2), one(g1, g2), one(b1, b2))
}
