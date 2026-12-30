//! phx in a window: the page of `ui/`, with the engine behind it in the same program. Nothing listens on the network.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod focus;
mod pictures;
mod window;

use phx_engine::settings::Place;
use std::path::PathBuf;
use std::process::ExitCode;
use tauri::RunEvent;

const USAGE: &str = "usage: phx-desktop [folder] [--focus]

  folder    opens it in a tab
  --focus   focus mode (bspwm only): phx is usable only while it is the one window, in fullscreen";

struct Args {
    folder: Option<PathBuf>,
    focus: bool,
}

/// `cwd`: where it was called from.
fn read_args(args: impl IntoIterator<Item = String>, cwd: &std::path::Path) -> Result<Args, String> {
    let mut read = Args { folder: None, focus: false };
    for arg in args {
        match arg.as_str() {
            "--focus" | "--foco" => read.focus = true,
            option if option.starts_with('-') => return Err(USAGE.into()),
            folder => {
                let folder = phx_base::paths::resolve(cwd, &phx_base::paths::expand_home(folder));
                if !folder.is_dir() {
                    return Err(format!("not a directory: {}", folder.display()));
                }
                read.folder = Some(folder);
            }
        }
    }
    Ok(read)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The models' programs start phx's tools as `<this program> mcp <name>`.
    if let [mcp, name] = &args[..]
        && mcp == "mcp"
    {
        return phx_engine::mcp::main(name);
    }
    let here = std::env::current_dir().unwrap_or_default();
    match read_args(args, &here).and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<(), String> {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            // A second start only shows the window, on the folder asked for.
            match read_args(args.into_iter().skip(1), cwd.as_ref()) {
                Ok(args) => window::show(app, args.folder, args.focus),
                Err(why) => eprintln!("{why}"),
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("phx", pictures::serve)
        .invoke_handler(commands::all())
        .setup(move |app| {
            // The engine runs on Tauri's runtime.
            let engine = tauri::async_runtime::block_on(async { phx_engine::start(Place::Window, args.folder) });
            window::open(app.handle(), engine, args.focus)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .map_err(|e| format!("could not open the window: {e}"))?;
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            // The programs of the models end with it.
            tauri::async_runtime::block_on(window::engine(app).close());
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_seen_from_where_it_was_called() {
        let read = |args: &[&str]| read_args(args.iter().map(ToString::to_string), "/usr".as_ref());
        assert_eq!(read(&["bin", "--focus"]).ok().and_then(|a| a.folder), Some("/usr/bin".into()));
        assert!(read(&["missing"]).is_err() && read(&["--rm"]).is_err());
    }
}
