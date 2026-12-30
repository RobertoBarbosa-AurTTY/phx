//! `phx://localhost/…`: the pictures of the chat, the pages of the books and the logos, for the page's `<img>`.
use crate::window;
use phx_pages::{icons, library};
use std::borrow::Cow;
use std::collections::HashMap;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

/// A page is drawn at one of these widths.
const WIDTHS: [u32; 2] = [360, 1600];

struct Picture {
    data: Cow<'static, [u8]>,
    mime: String,
    /// The address says which version it is: it can be kept.
    keeps: bool,
}

pub fn serve<R: Runtime>(context: UriSchemeContext<'_, R>, request: Request<Vec<u8>>, answer: UriSchemeResponder) {
    // Only the page of the window, not a frame of another site.
    let engine = context.app_handle().state::<phx_engine::Handle>().inner().clone();
    let known = context.webview_label() == window::LABEL || request.uri().path() == "/image";
    tauri::async_runtime::spawn(async move {
        let found = if known { find(&engine, &request).await } else { None };
        answer.respond(response(found));
    });
}

async fn find(engine: &phx_engine::Handle, request: &Request<Vec<u8>>) -> Option<Picture> {
    let query = request.uri().query().unwrap_or_default();
    let mut query: HashMap<String, String> = url::form_urlencoded::parse(query.as_bytes()).into_owned().collect();
    match request.uri().path() {
        "/image" => match (query.remove("id"), query.remove("src")) {
            (Some(id), _) => {
                let image = engine.picture(id).await?;
                let data = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &image.data).ok()?;
                let mime = Some(image.mime.clone()).filter(|m| m.starts_with("image/") && !m.contains("svg"))?;
                Some(Picture { data: data.into(), mime, keeps: true })
            }
            (None, Some(src)) => {
                let file = engine.image_file(src).await?;
                let kind = file.extension()?.to_string_lossy().to_lowercase();
                let mime = format!("image/{}", if kind == "jpg" { "jpeg" } else { &kind });
                Some(Picture { data: tokio::fs::read(&file).await.ok()?.into(), mime, keeps: false })
            }
            _ => None,
        },
        "/page" => {
            let width = query.get("width")?.parse().ok().filter(|w| WIDTHS.contains(w))?;
            let page = library::page(query.get("slug")?, query.get("page")?.parse().ok()?, width).await.ok()?;
            Some(Picture { data: page.to_vec().into(), mime: "image/webp".into(), keeps: true })
        }
        "/icon" => {
            let (data, mime) = icons::icon(query.get("name")?, query.contains_key("dark")).await?;
            Some(Picture { data: data.into(), mime: mime.into(), keeps: true })
        }
        _ => None,
    }
}

fn response(found: Option<Picture>) -> Response<Cow<'static, [u8]>> {
    let mut to = Response::builder().header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    let Some(picture) = found else {
        return to.status(StatusCode::NOT_FOUND).body(Cow::default()).unwrap_or_default();
    };
    let keep = if picture.keeps { "private, max-age=31536000, immutable" } else { "no-store" };
    to = to.header(header::CONTENT_TYPE, picture.mime).header(header::CACHE_CONTROL, keep);
    // A logo came from the web: opened on its own, it may run nothing.
    to = to.header(header::CONTENT_SECURITY_POLICY, "default-src 'none'; style-src 'unsafe-inline'; sandbox");
    to.body(picture.data).unwrap_or_default()
}
