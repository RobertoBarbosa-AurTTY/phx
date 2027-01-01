//! The window: what may be opened from it, and closing it without losing an answer.
use crate::focus;
use phx_engine::Handle;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use url::Url;

pub const LABEL: &str = "main";
/// `--color-bg` of the page, so that opening does not flash white.
const BACKGROUND: tauri::window::Color = tauri::window::Color(0x0f, 0x11, 0x17, 0xff);

/// In focus mode nothing opens outside the window.
static FOCUS: AtomicBool = AtomicBool::new(false);

pub fn engine(app: &AppHandle) -> Handle {
    app.state::<Handle>().inner().clone()
}

/// The page itself, and not what it links to.
fn is_ours(url: &Url) -> bool {
    let dev = cfg!(not(feature = "embedded")) && url.host_str() == Some("127.0.0.1") && url.port() == Some(1420);
    let local = matches!(url.host_str(), Some("localhost" | "tauri.localhost"));
    dev || (url.scheme() == "tauri" && local) || (cfg!(windows) && url.host_str() == Some("tauri.localhost"))
}

/// The chat shows links written by a model: only the web and mail leave the window, never a file or an app's own scheme.
fn open_outside(url: &Url) {
    if FOCUS.load(Ordering::Relaxed) || !matches!(url.scheme(), "http" | "https" | "mailto") {
        return;
    }
    let (program, args): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("open", &[])
    } else if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else {
        ("xdg-open", &[])
    };
    let args: Vec<&str> = args.iter().copied().chain([url.as_str()]).collect();
    phx_base::shell::detach(program, &args);
}

pub fn open(app: &AppHandle, engine: Handle, focus: bool) -> tauri::Result<()> {
    app.manage(engine);
    app.manage(crate::commands::Checking::default());
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Phoenix")
        .inner_size(1280.0, 820.0)
        // Without one GTK says 0×0, which bspwm takes for a window of a fixed size and lets float. Small, to fit a tile.
        .min_inner_size(480.0, 360.0)
        // Opens filling the screen; the 1280×820 is the size it keeps once un-maximized.
        .maximized(true)
        // Windows: the top bar of the page has the buttons (`window-buttons.tsx`).
        .decorations(!cfg!(windows))
        .background_color(BACKGROUND)
        // The page takes the files dropped on it (a PDF for the library).
        .disable_drag_drop_handler()
        .zoom_hotkeys_enabled(true)
        .on_navigation(|url| {
            // The studio and the player of a video are frames: they come here too.
            let frame = url.as_str() == "about:blank" || url.host_str() == Some("www.youtube-nocookie.com");
            let stays = is_ours(url) || frame;
            if !stays {
                open_outside(url);
            }
            stays
        })
        .on_new_window(|url, _| {
            // A picture of the chat, whole, in a window of its own.
            if url.scheme() == "phx" && !FOCUS.load(Ordering::Relaxed) {
                return NewWindowResponse::Allow;
            }
            open_outside(&url);
            NewWindowResponse::Deny
        })
        .build()?;
    allow_microphone(&window);
    guard(&window);
    if focus {
        start_focus(&window);
    }
    Ok(())
}

pub fn show(app: &AppHandle, folder: Option<PathBuf>, focus: bool) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    if focus {
        start_focus(&window);
    }
    let _ = window.unminimize().and_then(|()| window.show()).and_then(|()| window.set_focus());
    if let Some(folder) = folder {
        engine(app).open_folder(folder);
    }
}

fn start_focus(window: &WebviewWindow) {
    if !FOCUS.swap(true, Ordering::Relaxed) {
        focus::start(window.clone());
    }
}

/// Closing ends everything, so an answer in the middle is asked about first.
fn guard(window: &WebviewWindow) {
    let win = window.clone();
    window.on_window_event(move |event| {
        let WindowEvent::CloseRequested { api, .. } = event else { return };
        api.prevent_close();
        let win = win.clone();
        tauri::async_runtime::spawn(async move {
            let app = win.app_handle();
            if !engine(app).busy().await {
                return app.exit(0);
            }
            let buttons = MessageDialogButtons::OkCancelCustom("Fechar mesmo assim".into(), "Continuar aberto".into());
            let question = app.dialog().message(
                "Há uma resposta em andamento. Fechar o phx vai interrompê-la; os agentes podem ser retomados depois.",
            );
            let question = question.title("phx").kind(MessageDialogKind::Warning).buttons(buttons).parent(&win);
            let app = app.clone();
            question.show(move |close| {
                if close {
                    app.exit(0);
                }
            });
        });
    });
}

/// The voice mode asks for the microphone, never the camera. WebKitGTK denies both unless the program answers.
#[cfg(target_os = "linux")]
fn allow_microphone(window: &WebviewWindow) {
    use webkit2gtk::glib::object::Cast;
    use webkit2gtk::{
        PermissionRequestExt, SettingsExt, UserMediaPermissionRequest, UserMediaPermissionRequestExt, WebViewExt,
    };
    let _ = window.with_webview(|webview| {
        let view = webview.inner();
        if let Some(settings) = WebViewExt::settings(&view) {
            settings.set_enable_media_stream(true);
        }
        view.connect_permission_request(|view, request| {
            let ours = view.uri().and_then(|uri| Url::parse(&uri).ok()).is_some_and(|url| is_ours(&url));
            match request.downcast_ref::<UserMediaPermissionRequest>() {
                Some(media) if ours && media.is_for_audio_device() && !media.is_for_video_device() => request.allow(),
                _ => request.deny(),
            }
            true
        });
    });
}

#[cfg(not(target_os = "linux"))]
fn allow_microphone(_: &WebviewWindow) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_own_page_stays_in_the_window() {
        let ours = |url: &str| is_ours(&Url::parse(url).unwrap());
        assert!(ours("tauri://localhost/memory?library") && ours("tauri://localhost/m3/index.html"));
        for other in [
            "https://example.com/",
            "file:///etc/passwd",
            "http://localhost:3000/",
            "tauri://evil/",
            "phx://localhost/image",
        ] {
            assert!(!ours(other), "{other}");
        }
    }
}
