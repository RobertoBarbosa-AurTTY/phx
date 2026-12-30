//! One set of icons for the whole screen: those of a Nerd Font, or plain Unicode with `PHX_PLAIN_ICONS=1`.
use std::sync::LazyLock;

macro_rules! icons {
    ($($name:ident: $nerd:literal, $plain:literal;)*) => {
        pub struct Icons { $(pub $name: &'static str,)* }
        const NERD: Icons = Icons { $($name: $nerd,)* };
        const PLAIN: Icons = Icons { $($name: $plain,)* };
    };
}

icons! {
    copy: "\u{F018F}", "⧉";
    check: "\u{F012C}", "✓";
    edit: "\u{F03EB}", "✎";
    save: "\u{F0193}", "✓";
    undo: "\u{F054C}", "↶";
    image: "\u{F02E9}", "▣";
    close: "\u{F0156}", "✕";
    cap_l: "\u{E0B6}", "▐";
    cap_r: "\u{E0B4}", "▌";
    trash: "\u{F01B4}", "✕";
    shield: "\u{F0565}", "◆";
    bug: "\u{F00E4}", "⤴";
    console: "\u{F018D}", "▤";
    alert: "\u{F0026}", "⚠";
    error: "\u{F0159}", "✗";
    branch: "\u{E725}", "⎇";
    plus: "\u{F0415}", "+";
    folder: "\u{F024B}", "▸";
    progress: "\u{F0996}", "◐";
    done: "\u{F05E0}", "✓";
    todo: "\u{F0766}", "○";
    plug: "\u{F06A5}", "●";
    file: "\u{F09EE}", "·";
    help: "\u{F0625}", "?";
    gauge: "\u{F029A}", "◔";
    filter: "\u{F0232}", "◉";
    chat: "\u{F0B79}", "◇";
    reply: "\u{F045A}", "↩";
    tools: "\u{F1064}", "⚙";
    agent: "\u{F06A9}", "◎";
    ticket: "\u{F0915}", "▭";
    sync: "\u{F04E6}", "⟳";
    reset: "\u{F06B0}", "↺";
    flash: "\u{F0241}", "⚡";
    expand: "\u{F013E}", "»";
    deepseek: "◈", "◈";
    grok: "⊘", "⊘";
}

/// `CTUI_PLAIN_ICONS` is its name in the first version.
pub static I: LazyLock<&'static Icons> = LazyLock::new(|| {
    let plain = ["PHX_PLAIN_ICONS", "CTUI_PLAIN_ICONS"].iter().any(|name| std::env::var_os(name).is_some());
    if plain { &PLAIN } else { &NERD }
});
