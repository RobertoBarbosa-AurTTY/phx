//! The models phx talks to besides Claude Code: DeepSeek and the free model (run inside Claude Code, through a local proxy)
//! and Grok (its own program, over ACP). And what they do for Claude: cheap tasks, delegated code and the radar.
pub mod choices;
pub mod counter;
pub mod deepseek;
pub mod delegate;
pub mod free;
pub mod grok;
pub mod helper;
pub mod keys;
pub mod mask;
pub mod proxy;
pub mod prune;
pub mod radar;
