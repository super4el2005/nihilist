//! NIHILIST marketplace. First response is server HTML, then the shell navigates
//! as a single page. The cabinet script is sent only to a signed-in browser.

mod seo;

use seo::Page;
use std::collections::VecDeque;
use std::fs::File;
use std::io::Read;
use std::path::Path as FsPath;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::{DefaultBodyLimit, Form, Path, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use cookie::{Cookie, SameSite};
use rusqlite::functions::FunctionFlags;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tower_http::timeout::TimeoutLayer;

const MAX_COVER: usize = 36 * 1024;
const MAX_PRESETS: i64 = 50;
const MAX_PRESET_NAME: usize = 24;
const MAX_DB: u64 = 6 * 1024 * 1024 * 1024;
const PAGE_CACHE: usize = 32;

#[derive(Clone)]
struct App {
    inner: Arc<Inner>,
}

struct Inner {
    db: Mutex<Connection>,
    http: reqwest::Client,
    base: String,
    seo_base: String,
    db_path: String,
    client_id: String,
    client_secret: String,
    secure: bool,
    cache: Mutex<VecDeque<Cached>>,
    generation: AtomicU64,
}

struct Cached {
    key: String,
    etag: String,
    body: String,
}

impl App {
    fn db<T, E: std::fmt::Display>(&self, f: impl FnOnce(&Connection) -> Result<T, E>) -> Result<T, String> {
        let conn = self.inner.db.lock().map_err(|_| "db".to_string())?;
        f(&conn).map_err(|err| err.to_string())
    }
}

struct User {
    id: i64,
    name: String,
    email: String,
}

struct Card {
    id: i64,
    host: String,
    name: String,
    description: String,
    public: bool,
    artwork: Option<String>,
}

#[derive(Serialize)]
struct MeUser {
    id: i64,
    name: String,
    email: String,
}

#[derive(Serialize)]
struct PresetCard {
    id: i64,
    host: String,
    name: String,
    description: String,
    #[serde(rename = "public")]
    public: bool,
    artwork: Option<String>,
}

#[derive(Serialize)]
struct PresetOut {
    id: i64,
    host: String,
    name: String,
    description: String,
    #[serde(rename = "public")]
    public: bool,
    artwork: Option<String>,
    js: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PresetIn {
    name: String,
    host: String,
    #[serde(default)]
    description: String,
    #[serde(default = "yes")]
    public: bool,
    js: String,
    cover_jpeg: Option<String>,
    cover_from: Option<i64>,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize, Default)]
struct CatalogQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    platform: String,
}

#[derive(Deserialize, Default)]
struct ListQuery {
    #[serde(default)]
    host: String,
    #[serde(default)]
    platform: String,
    #[serde(default)]
    mine: u8,
}

#[derive(Deserialize)]
struct DeletePresetForm {
    delete_id: i64,
}

#[derive(Deserialize)]
struct ThemeQuery {
    theme: String,
    #[serde(default)]
    back: String,
}

#[derive(Deserialize)]
struct CallbackQuery {
    #[serde(default)]
    code: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    error: String,
}

#[derive(Deserialize)]
struct YaToken {
    access_token: String,
}

#[derive(Deserialize)]
struct YaInfo {
    id: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    real_name: String,
    #[serde(default)]
    default_email: String,
    #[serde(default)]
    default_avatar_id: String,
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let db_path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "nihilist.db".to_string());
    if std::env::args().nth(1).as_deref() == Some("--assign-existing-presets") {
        match assign_existing_presets(&db_path) {
            Ok((changed, total)) => println!("Assigned {changed} presets; all {total} presets belong to the sole account."),
            Err(err) => {
                eprintln!("nihilist: {err}");
                std::process::exit(1);
            }
        }
        return;
    }
    let public_base = std::env::var("PUBLIC_BASE_URL").ok().filter(|base| !base.trim().is_empty());
    let base = public_base.as_deref().unwrap_or("http://127.0.0.1:8080").trim_end_matches('/').to_owned();
    let seo_base = public_base.as_deref().unwrap_or(seo::DEFAULT_ORIGIN).trim_end_matches('/').to_owned();
    let port: u16 = std::env::var("PORT").ok().and_then(|s| s.parse().ok()).unwrap_or(8080);
    let conn = open_db(&db_path).unwrap_or_else(|err| {
        eprintln!("nihilist: {err}");
        std::process::exit(1);
    });
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .pool_idle_timeout(Duration::from_secs(20))
        .build()
        .expect("http client");
    let app = App {
        inner: Arc::new(Inner {
            db: Mutex::new(conn),
            http,
            secure: base.starts_with("https://"),
            base,
            seo_base,
            db_path,
            client_id: std::env::var("YANDEX_CLIENT_ID").unwrap_or_default(),
            client_secret: std::env::var("YANDEX_CLIENT_SECRET").unwrap_or_default(),
            cache: Mutex::new(VecDeque::with_capacity(PAGE_CACHE)),
            generation: AtomicU64::new(1),
        }),
    };
    let router = Router::new()
        .route("/", get(root))
        .route("/health", get(health))
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(sitemap))
        .route("/sitemaps/{file}", get(sitemap_part))
        .route("/favicon.ico", get(|| static_asset("image/x-icon", include_bytes!("brand/favicon.ico"))))
        .route("/favicon.svg", get(|| static_asset("image/svg+xml", include_bytes!("brand/favicon.svg"))))
        .route("/favicon-96.png", get(|| static_asset("image/png", include_bytes!("brand/favicon-96.png"))))
        .route("/apple-touch-icon.png", get(|| static_asset("image/png", include_bytes!("brand/apple-touch-icon.png"))))
        .route("/social-preview.jpg", get(|| static_asset("image/jpeg", include_bytes!("brand/social-preview.jpg"))))
        .route("/art/{file}", get(artwork))
        .route("/auth/callback", get(callback))
        .route("/api/me", get(api_me))
        .route("/api/suggestions", get(suggestions))
        .route("/api/presets", get(api_list).post(api_create).layer(DefaultBodyLimit::disable()))
        .route("/api/presets/{id}", get(api_one).put(api_update).delete(api_delete).layer(DefaultBodyLimit::disable()))
        .route("/api/presets/{id}/cover", get(api_preset_cover))
        .route("/{lang}", get(catalog))
        .route("/{lang}/help", get(help_page))
        .route("/{lang}/my", get(my_page).post(my_post).layer(DefaultBodyLimit::disable()))
        .route("/{lang}/preset/{id}", get(preset_page))
        .route("/{lang}/login", get(login))
        .route("/{lang}/theme", get(theme_set))
        .route("/{lang}/logout", post(logout))
        .layer(TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, Duration::from_secs(8)))
        .layer(middleware::from_fn(cors))
        .with_state(app);
    let addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&addr).await.unwrap_or_else(|err| {
        eprintln!("nihilist: {addr}: {err}");
        std::process::exit(1);
    });
    eprintln!("nihilist: http://{addr}");
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .unwrap_or_else(|err| eprintln!("nihilist: {err}"));
}

async fn cors(req: Request, next: Next) -> Response {
    let origin = req.headers().get(header::ORIGIN).cloned();
    let ext = origin
        .as_ref()
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| s.starts_with("chrome-extension://"));
    if req.method() == Method::OPTIONS {
        let mut res = StatusCode::NO_CONTENT.into_response();
        if ext {
            if let Some(origin) = origin {
                stamp_cors(&mut res, &origin);
            }
        }
        return res;
    }
    let mut res = next.run(req).await;
    if ext {
        if let Some(origin) = origin {
            stamp_cors(&mut res, &origin);
        }
    }
    res
}

fn stamp_cors(res: &mut Response, origin: &HeaderValue) {
    let headers = res.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin.clone());
    headers.insert(header::ACCESS_CONTROL_ALLOW_CREDENTIALS, HeaderValue::from_static("true"));
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("content-type, x-nihilist"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS"),
    );
    headers.insert(header::VARY, HeaderValue::from_static("Origin"));
}

async fn health() -> &'static str {
    "ok"
}

async fn static_asset(content_type: &'static str, bytes: &'static [u8]) -> Response {
    ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, "public, max-age=86400")], bytes).into_response()
}

async fn robots(State(app): State<App>) -> Response {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        format!("User-agent: *\nDisallow: /api/\nDisallow: /auth/\nSitemap: {}/sitemap.xml\n", app.inner.seo_base),
    ).into_response()
}

const SITEMAP_BATCH: i64 = 20_000;

async fn sitemap(State(app): State<App>) -> Response {
    let count: i64 = match app.db(|conn| conn.query_row("SELECT COUNT(*) FROM presets WHERE is_public = 1", [], |row| row.get(0))) {
        Ok(count) => count,
        Err(err) => return server_err(err),
    };
    if count <= SITEMAP_BATCH {
        return sitemap_entries(&app, 0);
    }
    let base = &app.inner.seo_base;
    let mut xml = String::from(r#"<?xml version="1.0" encoding="UTF-8"?><sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">"#);
    for page in 0..=(count - 1) / SITEMAP_BATCH {
        xml.push_str(&format!("<sitemap><loc>{}</loc></sitemap>", esc(&format!("{base}/sitemaps/{page}.xml"))));
    }
    xml.push_str("</sitemapindex>");
    sitemap_response(xml)
}

async fn sitemap_part(State(app): State<App>, Path(file): Path<String>) -> Response {
    let Some(offset) = file.strip_suffix(".xml").and_then(|page| page.parse::<i64>().ok())
        .filter(|page| *page >= 0).and_then(|page| page.checked_mul(SITEMAP_BATCH)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    sitemap_entries(&app, offset)
}

fn sitemap_entries(app: &App, offset: i64) -> Response {
    let entries = app.db(|conn| {
        let mut stmt = conn.prepare_cached("SELECT id FROM presets WHERE is_public = 1 ORDER BY id LIMIT ?1 OFFSET ?2")?;
        let rows = stmt.query_map(params![SITEMAP_BATCH, offset], |row| row.get::<_, i64>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    });
    match entries {
        Ok(ids) if offset != 0 && ids.is_empty() => StatusCode::NOT_FOUND.into_response(),
        Ok(ids) => sitemap_response(seo::sitemap(&app.inner.seo_base, offset == 0, &ids)),
        Err(err) => server_err(err),
    }
}

fn sitemap_response(xml: String) -> Response {
    ([(header::CONTENT_TYPE, "application/xml; charset=utf-8"), (header::CACHE_CONTROL, "public, max-age=300")], xml).into_response()
}

async fn root(State(app): State<App>, headers: HeaderMap) -> Response {
    let lang = cookie_value(&headers, "lang").filter(|v| v == "en" || v == "ru").unwrap_or_else(|| preferred_lang(&headers).to_string());
    let mut res = redirect(&format!("/{lang}"));
    res.headers_mut().insert(header::VARY, HeaderValue::from_static("Cookie, Accept-Language"));
    push_cookie(&mut res, &cookie_str("lang", &lang, 31_536_000, app.inner.secure, false));
    res
}

async fn catalog(State(app): State<App>, Path(lang): Path<String>, Query(q): Query<CatalogQuery>, headers: HeaderMap) -> Response {
    let Some(lang) = norm_lang(&lang) else {
        return redirect("/ru");
    };
    let user = session_user(&app, &headers);
    let fragment = is_fragment(&headers);
    let platform = if q.platform.is_empty() { "*" } else { q.platform.as_str() };
    let search = clip(q.q.trim(), 80);
    let key = format!("cat|{lang}|{}|{}|{}|{fragment}", theme_of(&headers), qenc(platform), qenc(&search));
    if user.is_none() {
        if let Some(res) = cached(&app, &key, &headers, lang) {
            return res;
        }
    }
    let cards = match app.db(|conn| list_public(conn, platform, &search, 200)) {
        Ok(cards) => cards,
        Err(err) => return server_err(err),
    };
    let main = render_catalog(lang, &search, platform, &cards);
    let page = if !search.is_empty() { Page::Search } else if platform != "*" { Page::Filter } else { Page::Catalog };
    if user.is_some() {
        return finish_private(&app, lang, &theme_of(&headers), user.as_ref(), &main, fragment, page);
    }
    finish_public(&app, &key, lang, &theme_of(&headers), &main, fragment, &headers, page)
}

async fn help_page(State(app): State<App>, Path(lang): Path<String>, headers: HeaderMap) -> Response {
    let Some(lang) = norm_lang(&lang) else {
        return redirect("/ru");
    };
    let user = session_user(&app, &headers);
    let main = render_help(lang);
    finish_private(&app, lang, &theme_of(&headers), user.as_ref(), &main, is_fragment(&headers), Page::Help)
}

async fn my_page(State(app): State<App>, Path(lang): Path<String>, headers: HeaderMap) -> Response {
    let Some(lang) = norm_lang(&lang) else {
        return redirect("/ru");
    };
    let user = session_user(&app, &headers);
    let fragment = is_fragment(&headers);
    let main = if let Some(user) = user.as_ref() {
        match app.db(|conn| list_mine(conn, user.id)) {
            Ok(cards) => render_my(lang, user, &cards),
            Err(err) => return server_err(err),
        }
    } else {
        render_login(lang, &app, false)
    };
    finish_private(&app, lang, &theme_of(&headers), user.as_ref(), &main, fragment, Page::Profile)
}

async fn my_post(State(app): State<App>, Path(lang): Path<String>, headers: HeaderMap, Form(form): Form<DeletePresetForm>) -> Response {
    let Some(lang) = norm_lang(&lang) else {
        return redirect("/ru");
    };
    if !same_site(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(user) = session_user(&app, &headers) else {
        return redirect(&format!("/{lang}/login"));
    };
    if let Err(err) = app.db(|conn| delete_owned(conn, user.id, form.delete_id)) {
        return text(StatusCode::BAD_REQUEST, err);
    }
    bump(&app);
    redirect(&format!("/{lang}/my"))
}

async fn preset_page(State(app): State<App>, Path((lang, id)): Path<(String, i64)>, headers: HeaderMap) -> Response {
    let Some(lang) = norm_lang(&lang) else {
        return redirect("/ru");
    };
    let user = session_user(&app, &headers);
    let fragment = is_fragment(&headers);
    let owner = user.as_ref().map(|u| u.id);
    let loaded = match app.db(|conn| load_preset(conn, id, owner)) {
        Ok(Some(preset)) => preset,
        Ok(None) => {
            let main = format!(r#"<section class="detail"><h1>{}</h1></section>"#, t(lang, "missing"));
            let mut response = finish_private(&app, lang, &theme_of(&headers), user.as_ref(), &main, fragment, Page::Missing);
            *response.status_mut() = StatusCode::NOT_FOUND;
            return response;
        }
        Err(err) => return server_err(err),
    };
    let main = render_preset(lang, &loaded);
    if user.is_none() && loaded.public {
        let key = format!("pre|{lang}|{}|{id}|{fragment}", theme_of(&headers));
        if let Some(res) = cached(&app, &key, &headers, lang) {
            return res;
        }
        return finish_public(&app, &key, lang, &theme_of(&headers), &main, fragment, &headers, Page::Preset(&loaded));
    }
    finish_private(&app, lang, &theme_of(&headers), user.as_ref(), &main, fragment, Page::Preset(&loaded))
}

async fn login(State(app): State<App>, Path(lang): Path<String>, headers: HeaderMap) -> Response {
    let Some(lang) = norm_lang(&lang) else {
        return redirect("/ru");
    };
    if session_user(&app, &headers).is_some() {
        return redirect(&format!("/{lang}/my"));
    }
    if app.inner.client_id.is_empty() || app.inner.client_secret.is_empty() {
        let main = render_login(lang, &app, true);
        return finish_private(&app, lang, &theme_of(&headers), None, &main, is_fragment(&headers), Page::Login);
    }
    let Some(state) = random_hex(16) else {
        return server_err("random".to_string());
    };
    let redirect_uri = format!("{}/auth/callback", app.inner.base);
    let url = format!(
        "https://oauth.yandex.ru/authorize?response_type=code&client_id={}&redirect_uri={}&state={}&scope=login:info%20login:email",
        qenc(&app.inner.client_id),
        qenc(&redirect_uri),
        qenc(&state)
    );
    let mut res = redirect(&url);
    res.headers_mut().insert("x-robots-tag", HeaderValue::from_static("noindex"));
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    push_cookie(&mut res, &cookie_str("oauth_state", &state, 600, app.inner.secure, true));
    push_cookie(&mut res, &cookie_str("oauth_lang", lang, 600, app.inner.secure, true));
    res
}

async fn callback(State(app): State<App>, Query(q): Query<CallbackQuery>, headers: HeaderMap) -> Response {
    let lang = cookie_value(&headers, "oauth_lang").filter(|v| v == "en" || v == "ru").unwrap_or_else(|| "ru".to_string());
    if !q.error.is_empty() || q.code.is_empty() {
        return redirect(&format!("/{lang}/login"));
    }
    if cookie_value(&headers, "oauth_state").as_deref() != Some(q.state.as_str()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let redirect_uri = format!("{}/auth/callback", app.inner.base);
    let body = format!(
        "grant_type=authorization_code&code={}&client_id={}&client_secret={}&redirect_uri={}",
        qenc(&q.code),
        qenc(&app.inner.client_id),
        qenc(&app.inner.client_secret),
        qenc(&redirect_uri)
    );
    let token = app
        .inner
        .http
        .post("https://oauth.yandex.ru/token")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await;
    let Ok(token_res) = token else {
        return redirect(&format!("/{lang}/login"));
    };
    let Ok(token_json) = token_res.json::<YaToken>().await else {
        return redirect(&format!("/{lang}/login"));
    };
    let info = app
        .inner
        .http
        .get("https://login.yandex.ru/info?format=json")
        .header(header::AUTHORIZATION, format!("OAuth {}", token_json.access_token))
        .send()
        .await;
    let Ok(info_res) = info else {
        return redirect(&format!("/{lang}/login"));
    };
    let Ok(info) = info_res.json::<YaInfo>().await else {
        return redirect(&format!("/{lang}/login"));
    };
    let name = if !info.display_name.is_empty() {
        info.display_name
    } else if !info.real_name.is_empty() {
        info.real_name
    } else {
        "Yandex".to_string()
    };
    let avatar = if info.default_avatar_id.is_empty() {
        String::new()
    } else {
        format!("https://avatars.yandex.net/get-yapic/{}/islands-200", info.default_avatar_id)
    };
    let Some(token) = random_hex(32) else {
        return server_err("random".to_string());
    };
    let saved = app.db(|conn| -> rusqlite::Result<()> {
        let now = now();
        conn.execute("DELETE FROM sessions WHERE expires_at < ?1", params![now])?;
        conn.execute(
            "INSERT INTO users (yandex_id, name, email, avatar, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(yandex_id) DO UPDATE SET name = excluded.name, email = excluded.email, avatar = excluded.avatar",
            params![info.id, name, info.default_email, avatar, now],
        )?;
        let id: i64 = conn.query_row("SELECT id FROM users WHERE yandex_id = ?1", params![info.id], |row| row.get(0))?;
        conn.execute(
            "INSERT INTO sessions (token, user_id, expires_at) VALUES (?1, ?2, ?3)",
            params![token, id, now + 30 * 24 * 3600],
        )?;
        Ok(())
    });
    if let Err(err) = saved {
        return server_err(err);
    }
    let mut res = redirect(&format!("/{lang}/my"));
    push_cookie(&mut res, &cookie_str("nihilist_session", &token, 30 * 24 * 3600, app.inner.secure, true));
    push_cookie(&mut res, &cookie_str("oauth_state", "", 0, app.inner.secure, true));
    res
}

async fn theme_set(State(app): State<App>, Path(lang): Path<String>, Query(q): Query<ThemeQuery>) -> Response {
    let lang = norm_lang(&lang).unwrap_or("ru");
    let theme = if q.theme == "dark" { "dark" } else { "light" };
    let back = safe_back(&q.back, lang);
    let mut res = redirect(&back);
    push_cookie(&mut res, &cookie_str("theme", theme, 31_536_000, app.inner.secure, false));
    res
}

async fn logout(State(app): State<App>, Path(lang): Path<String>, headers: HeaderMap) -> Response {
    let lang = norm_lang(&lang).unwrap_or("ru");
    if !same_site(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Some(token) = cookie_value(&headers, "nihilist_session") {
        let _ = app.db(|conn| conn.execute("DELETE FROM sessions WHERE token = ?1", params![token]));
    }
    let mut res = redirect(&format!("/{lang}"));
    push_cookie(&mut res, &cookie_str("nihilist_session", "", 0, app.inner.secure, true));
    res
}

async fn suggestions(State(app): State<App>, Query(q): Query<CatalogQuery>) -> Response {
    let search = clip(q.q.trim(), 80);
    if search.is_empty() {
        return Json(json!({ "presets": [] })).into_response();
    }
    let platform = if q.platform.is_empty() { "*" } else { &q.platform };
    match app.db(|conn| list_public(conn, platform, &search, 8)) {
        Ok(cards) => Json(json!({ "presets": cards.iter().map(|card| {
            json!({ "id": card.id, "name": card.name, "host": card.host })
        }).collect::<Vec<_>>() })).into_response(),
        Err(err) => server_err(err),
    }
}

async fn api_me(State(app): State<App>, headers: HeaderMap) -> Response {
    match session_user(&app, &headers) {
        Some(user) => Json(json!({ "user": MeUser { id: user.id, name: user.name, email: user.email } })).into_response(),
        None => json_err(StatusCode::UNAUTHORIZED, "auth"),
    }
}

async fn api_list(State(app): State<App>, Query(q): Query<ListQuery>, headers: HeaderMap) -> Response {
    if q.mine == 1 {
        let Some(user) = session_user(&app, &headers) else {
            return json_err(StatusCode::UNAUTHORIZED, "auth");
        };
        return match app.db(|conn| list_mine(conn, user.id)) {
            Ok(cards) => Json(json!({ "presets": cards.iter().map(card_json).collect::<Vec<_>>() })).into_response(),
            Err(err) => server_err(err),
        };
    }
    let host = if !q.host.is_empty() {
        q.host
    } else if !q.platform.is_empty() {
        q.platform
    } else {
        "*".to_string()
    };
    match app.db(|conn| list_public(conn, &host, "", 200)) {
        Ok(cards) => Json(json!({ "presets": cards.iter().map(card_json).collect::<Vec<_>>() })).into_response(),
        Err(err) => server_err(err),
    }
}

async fn api_one(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Response {
    let owner = session_user(&app, &headers).map(|u| u.id);
    match app.db(|conn| load_preset(conn, id, owner)) {
        Ok(Some(preset)) => Json(preset).into_response(),
        Ok(None) => json_err(StatusCode::NOT_FOUND, "missing"),
        Err(err) => server_err(err),
    }
}

async fn api_preset_cover(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Response {
    let owner = session_user(&app, &headers).map(|user| user.id);
    match app.db(|conn| load_cover(conn, id, owner)) {
        Ok(Some(cover)) => ([
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::CACHE_CONTROL, "private, no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ], cover).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(err) => server_err(err),
    }
}

async fn api_create(State(app): State<App>, headers: HeaderMap, Json(input): Json<PresetIn>) -> Response {
    if !api_csrf(&headers) {
        return json_err(StatusCode::FORBIDDEN, "csrf");
    }
    let Some(user) = session_user(&app, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "auth");
    };
    match app.db(|conn| insert_preset(conn, &app.inner.db_path, Some(user.id), &input)) {
        Ok(id) => {
            bump(&app);
            Json(json!({ "id": id })).into_response()
        }
        Err(err) => json_err(StatusCode::BAD_REQUEST, &err),
    }
}

async fn api_update(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Json(input): Json<PresetIn>) -> Response {
    if !api_csrf(&headers) {
        return json_err(StatusCode::FORBIDDEN, "csrf");
    }
    let Some(user) = session_user(&app, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "auth");
    };
    match app.db(|conn| update_preset(conn, &app.inner.db_path, user.id, id, &input)) {
        Ok(()) => {
            bump(&app);
            StatusCode::NO_CONTENT.into_response()
        }
        Err(err) => json_err(StatusCode::BAD_REQUEST, &err),
    }
}

async fn api_delete(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Response {
    if !api_csrf(&headers) {
        return json_err(StatusCode::FORBIDDEN, "csrf");
    }
    let Some(user) = session_user(&app, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "auth");
    };
    match app.db(|conn| delete_owned(conn, user.id, id)) {
        Ok(()) => {
            bump(&app);
            StatusCode::NO_CONTENT.into_response()
        }
        Err(err) => json_err(StatusCode::BAD_REQUEST, &err),
    }
}

fn finish_public(app: &App, key: &str, lang: &str, theme: &str, main: &str, fragment: bool, headers: &HeaderMap, page: Page<'_>) -> Response {
    let body = document(lang, theme, None, main, fragment, page.metadata(&app.inner.seo_base, lang));
    let gen = app.inner.generation.load(Ordering::Relaxed);
    let etag = format!("\"{gen:x}-{:x}\"", fnv(&body));
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
        let mut res = StatusCode::NOT_MODIFIED.into_response();
        res.headers_mut().insert(header::ETAG, HeaderValue::from_str(&etag).unwrap_or(HeaderValue::from_static("\"0\"")));
        res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        res.headers_mut().insert(header::VARY, HeaderValue::from_static("Cookie, X-Nihilist"));
        return res;
    }
    if let Ok(mut cache) = app.inner.cache.lock() {
        if let Some(pos) = cache.iter().position(|item| item.key == key) {
            cache.remove(pos);
        }
        cache.push_back(Cached { key: key.to_string(), etag: etag.clone(), body: body.clone() });
        while cache.len() > PAGE_CACHE {
            cache.pop_front();
        }
    }
    html_response(lang, &body, Some(&etag), true)
}

fn finish_private(app: &App, lang: &str, theme: &str, user: Option<&User>, main: &str, fragment: bool, page: Page<'_>) -> Response {
    html_response(lang, &document(lang, theme, user, main, fragment, page.metadata(&app.inner.seo_base, lang)), None, false)
}

fn cached(app: &App, key: &str, headers: &HeaderMap, lang: &str) -> Option<Response> {
    let cache = app.inner.cache.lock().ok()?;
    let item = cache.iter().rev().find(|item| item.key == key)?;
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(item.etag.as_str()) {
        let mut res = StatusCode::NOT_MODIFIED.into_response();
        res.headers_mut().insert(header::ETAG, HeaderValue::from_str(&item.etag).ok()?);
        res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        res.headers_mut().insert(header::VARY, HeaderValue::from_static("Cookie, X-Nihilist"));
        return Some(res);
    }
    Some(html_response(lang, &item.body, Some(&item.etag), true))
}

fn html_response(lang: &str, body: &str, etag: Option<&str>, public: bool) -> Response {
    let mut res = Html(body.to_string()).into_response();
    let headers = res.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::VARY, HeaderValue::from_static("Cookie, X-Nihilist"));
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(if public { "no-cache" } else { "private, no-store" }),
    );
    if let Some(etag) = etag {
        if let Ok(value) = HeaderValue::from_str(etag) {
            headers.insert(header::ETAG, value);
        }
    }
    if let Ok(value) = HeaderValue::from_str(lang) {
        headers.insert(header::CONTENT_LANGUAGE, value);
    }
    res
}

fn bump(app: &App) {
    app.inner.generation.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut cache) = app.inner.cache.lock() {
        cache.clear();
    }
}

fn document(lang: &str, theme: &str, user: Option<&User>, main: &str, fragment: bool, metadata: seo::Metadata) -> String {
    let seo::Metadata { title, tags } = metadata;
    let other = if lang == "en" { "ru" } else { "en" };
    let account = if user.is_some() {
        format!(
            r#"<a class="icon profile-link" href="/{lang}/my" data-spa aria-label="{}">{PROFILE}</a>"#,
            t(lang, "profile"),
        )
    } else {
        format!(r#"<a class="pill on" href="/{lang}/login"><span>{}</span></a>"#, t(lang, "login"))
    };
    let next_theme = if theme == "dark" { "light" } else { "dark" };
    let user_flag = if user.is_some() { "1" } else { "0" };
    let navigation_error = t(lang, "navigation_error");
    let top = format!(
        r#"<header class="top" data-lang="{lang}" data-user="{user_flag}" data-error="{navigation_error}">
  <a class="brand" href="/{lang}" data-spa>{logo}</a>
  <span class="div">/</span>
  <nav class="links">
    <a class="pill catalog-link" href="/{lang}" data-spa><span>{catalog}</span></a>
    <a class="pill" href="/{lang}/help" data-spa><span>{help}</span></a>
  </nav>
  <form class="search" data-spa action="/{lang}" method="get">
    <input type="text" name="q" maxlength="80" placeholder="{search}" aria-label="{search}" autocomplete="off" role="combobox" aria-autocomplete="list" aria-expanded="false" aria-controls="suggestions">
    <div id="suggestions" class="suggestions" role="listbox" aria-label="{search}" hidden></div>
  </form>
  <a class="icon theme-link" href="/{lang}/theme?theme={next_theme}&amp;back=/{lang}" aria-label="{theme_label}">{moon}{sun}</a>
  <span class="div">/</span>
  <a class="lang" href="/{other}" data-spa hreflang="{other}">{other_label}</a>
  {account}
</header>"#,
        logo = LOGO,
        catalog = t(lang, "catalog"),
        help = t(lang, "help"),
        search = t(lang, "search"),
        theme_label = t(lang, "theme"),
        moon = MOON,
        sun = SUN,
        other_label = other.to_uppercase(),
    );
    let content = format!(r#"<main id="main" data-title="{}">{main}</main>"#, esc(&title));
    let footer = format!(
        r#"<footer id="market-footer" class="market-footer"><span>{}</span><span>{} <a href="mailto:nihilist.support@yandex.ru">nihilist.support@yandex.ru</a></span></footer>"#,
        t(lang, "footer_about"),
        t(lang, "footer_support"),
    );
    if fragment {
        return format!(r#"<template id="page-seo">{tags}</template>{top}{content}{footer}"#);
    }
    format!(r#"<!doctype html>
<html lang="{lang}" data-theme="{theme}" data-user="{user_flag}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="yandex-verification" content="ec4d6274783ace63" />
<title>{title}</title>
<link rel="icon" href="/favicon.ico" sizes="any">
<link rel="icon" href="/favicon-96.png" type="image/png" sizes="96x96">
<link rel="icon" href="/favicon.svg" type="image/svg+xml" sizes="any">
<link rel="apple-touch-icon" href="/apple-touch-icon.png">
{tags}
<style>{CSS}</style>
</head>
<body>
{top}
{content}
{footer}
<p id="toast" class="toast" role="status" aria-atomic="true"></p>
<script>{BOOT}</script>
</body>
</html>"#, title = esc(&title))
}

const PLATFORMS: [(&str, &str, &str); 5] = [
    ("music.yandex.ru", "Я.Музыка", ICO_MUSIC),
    ("vk.com", "VK", ICO_VK),
    ("open.spotify.com", "Spotify", ICO_SPOTIFY),
    ("web.telegram.org", "Telegram", ICO_TELEGRAM),
    ("www.youtube.com", "YouTube", ICO_YOUTUBE),
];

fn render_catalog(lang: &str, q: &str, platform: &str, cards: &[Card]) -> String {
    let mut platforms = String::new();
    for (id, label, icon) in std::iter::once(("*", t(lang, "all"), "")).chain(PLATFORMS) {
        let on = if platform == id { " on" } else { "" };
        let mut query = Vec::new();
        if id != "*" { query.push(format!("platform={id}")); }
        if !q.is_empty() { query.push(format!("q={}", qenc(q))); }
        let href = if query.is_empty() { format!("/{lang}") } else { format!("/{lang}?{}", query.join("&amp;")) };
        let current = if platform == id { " aria-current=\"true\"" } else { "" };
        let icon = if icon.is_empty() { String::new() } else { format!("<i>{icon}</i>") };
        platforms.push_str(&format!(
            r#"<a class="plat{on}" href="{href}" data-spa{current}>{icon}<b>{label}</b></a>"#
        ));
    }
    let featured = if cards.len() >= 5 { " featured" } else { "" };
    let mut hero = format!(
        r#"<div class="hero" tabindex="0" role="region" aria-label="{}"><div class="hero-track{featured}" style="--count:{}">"#,
        t(lang, "featured"), cards.len().clamp(1, 5),
    );
    let mut strip = String::new();
    for (i, card) in cards.iter().enumerate() {
        let name = esc(&card.name);
        let art = if i < 5 { hero_cover(card.artwork.as_deref(), i) } else { cover(card.artwork.as_deref()) };
        let id = card.id;
        if i < 5 {
            hero.push_str(&format!(
                r#"<a class="shot" href="/{lang}/preset/{id}" title="{name}" data-spa><span class="screen">{art}</span><span class="shot-cap"><b>{name}</b><em aria-hidden="true">→</em></span></a>"#
            ));
        } else {
            strip.push_str(&format!(
                r#"<a class="tile" href="/{lang}/preset/{id}" title="{name}" data-spa>{art}<span class="tile-cap"><b>{name}</b><em aria-hidden="true">→</em></span></a>"#
            ));
        }
    }
    hero.push_str("</div></div>");
    let strip = if strip.is_empty() {
        String::new()
    } else {
        format!(
            r#"<div class="strip-wrap"><button type="button" data-scroll="-1" aria-label="{}">‹</button><div class="strip" id="strip" tabindex="0" role="region" aria-label="{}">{strip}</div><button type="button" data-scroll="1" aria-label="{}">›</button></div>"#,
            t(lang, "previous"), t(lang, "more"), t(lang, "next"),
        )
    };
    if cards.is_empty() {
        hero = format!(r#"<p class="empty">{}</p>"#, t(lang, "empty"));
    }
    format!(r#"<h1 class="visually-hidden">{}</h1><nav class="platforms">{platforms}</nav>{hero}{strip}"#, t(lang, "catalog_heading"))
}

fn hero_cover(artwork: Option<&str>, position: usize) -> String {
    let Some(url) = artwork else { return String::new() };
    let portrait = match url {
        "/art/cinema.webp" if position == 1 => "/art/cinema-feature.webp",
        "/art/cinema.webp" => "/art/cinema-portrait.webp",
        "/art/alpenglow.webp" => "/art/alpenglow-portrait.webp",
        "/art/graphite.webp" => "/art/graphite-portrait.webp",
        "/art/focus.webp" => "/art/focus-portrait.webp",
        "/art/mono.webp" => "/art/mono-portrait.webp",
        _ => return cover(Some(url)),
    };
    format!(r#"<img class="portrait" src="{portrait}" alt="" decoding="async">"#)
}

fn cover(artwork: Option<&str>) -> String {
    artwork.map_or_else(String::new, |url| format!(r#"<img src="{}" alt="" decoding="async">"#, esc(url)))
}

fn render_help(lang: &str) -> String {
    let steps = if lang == "en" {
        [
            r#"<a href="https://github.com/super4el2005/nihilist/releases/latest/download/nihilist-extension.zip">Download the extension</a> and unzip it. Open <a href="chrome://extensions" data-chrome-link data-copied="Address copied. Paste it into the Chrome address bar." data-fallback="Enter chrome://extensions in the Chrome address bar."><code>chrome://extensions</code></a>, turn on Developer mode, then choose Load unpacked and select the folder."#,
            "Sign in from the extension, then open the site you want to customise.",
            "In the extension, open Marketplace and click a preset cover to apply it. Use Save to add it to My presets. Select Original to restore the site.",
            "Open the target site and turn on Dev next to the language button in the extension. Choose a local JS file and save it as a preset. The extension previews edits automatically, including while its popup is closed.",
        ]
    } else {
        [
            r#"<a href="https://github.com/super4el2005/nihilist/releases/latest/download/nihilist-extension.zip">Скачайте расширение</a> и распакуйте архив. На странице <a href="chrome://extensions" data-chrome-link data-copied="Адрес скопирован. Вставьте его в адресную строку Chrome." data-fallback="Введите chrome://extensions в адресной строке Chrome."><code>chrome://extensions</code></a> включите режим разработчика, нажмите «Загрузить распакованное расширение» и выберите папку."#,
            "Войдите из расширения, затем откройте сайт, который хотите изменить.",
            "В расширении откройте «Маркетплейс» и нажмите на обложку пресета. Кнопка «Сохранить» добавит его в «Мои пресеты». Чтобы вернуть вид сайта, выберите «Оригинал».",
            "Откройте нужный сайт и включите Dev рядом с кнопкой языка в расширении. Выберите локальный JS-файл и сохраните его как пресет. Правки применяются автоматически, даже когда окно расширения закрыто.",
        ]
    };
    let titles = if lang == "en" {
        ["Install the extension", "Sign in with Yandex", "Apply a preset", "Make your own"]
    } else {
        ["Установите расширение", "Войдите через Яндекс", "Примените пресет", "Сделайте свой пресет"]
    };
    let items: String = titles.into_iter().zip(steps).enumerate().map(|(i, (title, body))| {
        let n = i + 1;
        format!(r#"<li><div class="guide-step"><span aria-hidden="true">{n:02}</span><h2>{title}</h2></div><p>{body}</p></li>"#)
    }).collect();
    format!(
        r#"<section class="guide"><h1>{}</h1><ol role="list">{items}</ol></section>"#,
        t(lang, "help"),
    )
}

fn render_my(lang: &str, user: &User, cards: &[Card]) -> String {
    let list = if cards.is_empty() {
        format!(r#"<p class="profile-empty">{}</p>"#, t(lang, "empty"))
    } else {
        let rows: String = cards.iter().map(|card| {
            let name = esc(&card.name);
            let host = if card.host == "*" { t(lang, "any_site").to_owned() } else { esc(&card.host) };
            let visibility = if card.public { t(lang, "listed") } else { t(lang, "private") };
            let art = cover(card.artwork.as_deref());
            let id = card.id;
            let delete = t(lang, "delete");
            format!(
                r#"<li class="profile-preset">
  <a class="profile-preset-link" href="/{lang}/preset/{id}" data-spa>
    <span class="profile-thumb" aria-hidden="true">{art}</span>
    <span class="profile-preset-info"><strong>{name}</strong><small>{host}</small></span>
  </a>
  <span class="profile-visibility">{visibility}</span>
  <form method="post" action="/{lang}/my" data-spa>
    <input type="hidden" name="delete_id" value="{id}">
    <button class="pill" type="submit"><span>{delete}</span></button>
  </form>
</li>"#
            )
        }).collect();
        format!(r#"<ul class="profile-list" role="list">{rows}</ul>"#)
    };
    format!(
        r#"<section class="cabinet">
<div class="profile-heading">
  <h1>{name}</h1>
  <form method="post" action="/{lang}/logout" data-spa><button type="submit" class="pill"><span>{logout}</span></button></form>
</div>
<div class="profile-library">
  <h2>{mine}</h2>
</div>
{list}
</section>"#,
        logout = t(lang, "logout"),
        mine = t(lang, "my"),
        name = esc(&user.name),
    )
}

fn service_link(host: &str, label: &str) -> String {
    let Ok(url) = reqwest::Url::parse(&format!("https://{host}/")) else {
        return String::new();
    };
    if url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() || url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return String::new();
    }
    format!(r#"<a class="pill" href="{}" target="_blank" rel="noopener noreferrer"><span>{} <span aria-hidden="true">↗</span></span></a>"#, esc(url.as_str()), esc(label))
}

fn render_preset(lang: &str, preset: &PresetOut) -> String {
    let artwork = cover(preset.artwork.as_deref());
    let artwork = if artwork.is_empty() { artwork } else { format!(r#"<div class="detail-art">{artwork}</div>"#) };
    let description = if preset.description.is_empty() { String::new() } else {
        format!("<p>{}</p>", esc(&blurb(lang, &preset.name, &preset.description)))
    };
    let target = if preset.host == "*" {
        let links: String = PLATFORMS.iter().map(|(host, label, _)| service_link(host, label)).collect();
        format!(r#"<p class="lead">{}</p><div class="detail-services">{links}</div>"#, t(lang, "any_site"))
    } else {
        let label = PLATFORMS.iter().find(|(host, _, _)| *host == preset.host)
            .map_or(preset.host.as_str(), |(_, label, _)| *label);
        let link = service_link(&preset.host, label);
        if link.is_empty() {
            format!(r#"<p class="lead">{}</p>"#, esc(&preset.host))
        } else {
            format!(r#"<div class="detail-services">{link}</div>"#)
        }
    };
    let code = if preset.js.is_empty() { String::new() } else {
        format!(r#"<details class="detail-code"><summary>{}</summary><pre><code>{}</code></pre></details>"#, t(lang, "show_js"), esc(&preset.js))
    };
    format!(
        r#"<article class="detail">
<div class="detail-split">
  <div class="detail-info">
    <h1>{name}</h1>
    {description}
    {target}
  </div>
  {artwork}
</div>
{code}
</article>"#,
        name = esc(&preset.name),
    )
}

fn render_login(lang: &str, app: &App, missing: bool) -> String {
    let note = if missing || app.inner.client_id.is_empty() {
        format!("<p class=\"lead\">{}</p>", t(lang, "oauth_missing"))
    } else {
        String::new()
    };
    format!(
        "<section class=\"login\"><h1>NIHILIST</h1>{note}<a class=\"pill on\" href=\"/{lang}/login\">{login}</a></section>",
        login = t(lang, "login")
    )
}

fn blurb(lang: &str, name: &str, description: &str) -> String {
    if lang == "en" {
        match name {
            "Альпенглоу" => "Golden-hour palette for Yandex Music.".to_string(),
            "Кинотеатр" => "Dark cinema palette with scarlet accents.".to_string(),
            "Graphite" => "Dark graphite interface.".to_string(),
            "Фокус" => "A calm, light palette with forest-green accents.".to_string(),
            "Монохром" => "Grayscale media with a violet accent.".to_string(),
            "Архитектура" => "Stone and paper.".to_string(),
            "Океан" => "Deep water palette.".to_string(),
            "Натура" => "Leaf and soil.".to_string(),
            "Неон" => "Night city neon.".to_string(),
            _ => description.to_string(),
        }
    } else if description.is_empty() {
        name.to_string()
    } else {
        description.to_string()
    }
}

fn t(lang: &str, key: &str) -> &'static str {
    let en = lang == "en";
    match key {
        "footer_about" => if en { "Nihilist is a tool for customizing the frontend of any website." } else { "Nihilist - инструмент для кастомизации фронтенда любого сайта." },
        "footer_support" => if en { "Feature requests and bugs" } else { "Идеи и баги" },
        "catalog" => if en { "Catalog" } else { "Каталог" },
        "catalog_heading" => if en { "Website presets" } else { "Пресеты для сайтов" },
        "my" => if en { "My presets" } else { "Мои пресеты" },
        "login" => if en { "Sign in" } else { "Войти" },
        "logout" => if en { "Sign out" } else { "Выйти" },
        "search" => if en { "Search presets" } else { "Поиск пресетов" },
        "navigation_error" => if en { "Could not load the page. Try again." } else { "Не удалось загрузить страницу. Попробуйте ещё раз." },
        "theme" => if en { "Theme" } else { "Тема" },
        "featured" => if en { "Featured presets" } else { "Главные пресеты" },
        "previous" => if en { "Previous" } else { "Назад" },
        "next" => if en { "Next" } else { "Вперёд" },
        "all" => if en { "All" } else { "Все" },
        "more" => if en { "All presets" } else { "Все пресеты" },
        "results" => if en { "Results" } else { "Результаты" },
        "listed" => if en { "In catalog" } else { "В каталоге" },
        "private" => if en { "Private" } else { "Личный" },
        "help" => if en { "How to use" } else { "Как пользоваться" },
        "profile" => if en { "Profile" } else { "Профиль" },
        "any_site" => if en { "Works on any website" } else { "Подходит для любого сайта" },
        "show_js" => if en { "View JavaScript" } else { "Посмотреть JavaScript" },
        "delete" => if en { "Delete" } else { "Удалить" },
        "empty" => if en { "No presets yet." } else { "Пресетов пока нет." },
        "missing" => if en { "Preset not found." } else { "Пресет не найден." },
        "oauth_missing" => if en { "Yandex sign-in needs YANDEX_CLIENT_ID and YANDEX_CLIENT_SECRET on the server." } else { "Вход через Яндекс заработает, когда на сервере будут YANDEX_CLIENT_ID и YANDEX_CLIENT_SECRET." },
        _ => "",
    }
}

const OWNER_MIGRATION: &str = "assign_existing_presets";
const MIGRATIONS_TABLE: &str = "CREATE TABLE IF NOT EXISTS app_migrations (name TEXT PRIMARY KEY)";

fn assign_existing_presets(path: &str) -> Result<(usize, i64), String> {
    use rusqlite::{OpenFlags, TransactionBehavior};

    let mut conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|e| e.to_string())?;
    conn.busy_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
    let (accounts, user_id): (i64, Option<i64>) = tx.query_row("SELECT COUNT(*), MIN(id) FROM users", [], |row| {
        Ok((row.get(0)?, row.get(1)?))
    }).map_err(|e| e.to_string())?;
    let Some(user_id) = user_id.filter(|_| accounts == 1) else {
        return Err(format!("expected exactly one account, found {accounts}"));
    };

    tx.execute_batch(MIGRATIONS_TABLE).map_err(|e| e.to_string())?;
    let changed = tx.execute("UPDATE presets SET user_id = ?1 WHERE user_id IS NOT ?1", [user_id])
        .map_err(|e| e.to_string())?;
    let total = tx.query_row("SELECT COUNT(*) FROM presets WHERE user_id = ?1", [user_id], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    tx.execute("INSERT OR IGNORE INTO app_migrations (name) VALUES (?1)", [OWNER_MIGRATION]).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok((changed, total))
}

fn open_db(path: &str) -> Result<Connection, String> {
    if let Some(parent) = FsPath::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let mut conn = Connection::open(path).map_err(|e| e.to_string())?;
    conn.create_scalar_function("unicode_lower", 1, FunctionFlags::SQLITE_DETERMINISTIC | FunctionFlags::SQLITE_UTF8, |ctx| {
        Ok(ctx.get::<String>(0)?.to_lowercase())
    }).map_err(|e| e.to_string())?;
    conn.busy_timeout(Duration::from_millis(2000)).map_err(|e| e.to_string())?;
    conn.pragma_update(None, "journal_mode", "WAL").map_err(|e| e.to_string())?;
    conn.pragma_update(None, "synchronous", "NORMAL").map_err(|e| e.to_string())?;
    conn.pragma_update(None, "temp_store", "MEMORY").map_err(|e| e.to_string())?;
    conn.pragma_update(None, "cache_size", -2048i64).map_err(|e| e.to_string())?;
    conn.pragma_update(None, "wal_autocheckpoint", 1000i64).map_err(|e| e.to_string())?;
    conn.pragma_update(None, "foreign_keys", "ON").map_err(|e| e.to_string())?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS users (
            id INTEGER PRIMARY KEY,
            yandex_id TEXT NOT NULL UNIQUE,
            name TEXT NOT NULL,
            email TEXT NOT NULL DEFAULT '',
            avatar TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS sessions (
            token TEXT PRIMARY KEY,
            user_id INTEGER NOT NULL,
            expires_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS presets (
            id INTEGER PRIMARY KEY,
            user_id INTEGER,
            host TEXT NOT NULL,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            is_public INTEGER NOT NULL DEFAULT 1,
            js TEXT NOT NULL,
            artwork TEXT,
            cover_jpeg BLOB,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS presets_public_host ON presets(is_public, host);
        CREATE INDEX IF NOT EXISTS presets_user ON presets(user_id);
        CREATE INDEX IF NOT EXISTS users_yandex ON users(yandex_id);",
    )
    .map_err(|e| e.to_string())?;
    conn.execute_batch(MIGRATIONS_TABLE).map_err(|e| e.to_string())?;
    migrate_presets(&mut conn).map_err(|e| format!("preset migration: {e}"))?;
    let owner_migrated: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM app_migrations WHERE name = ?1)", [OWNER_MIGRATION], |row| row.get(0),
    ).map_err(|e| e.to_string())?;
    if !owner_migrated {
        seed(&conn)?;
    }
    Ok(conn)
}

fn migrate_presets(conn: &mut Connection) -> rusqlite::Result<()> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let legacy: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('presets') WHERE name = 'payload')",
        [],
        |row| row.get(0),
    )?;
    if legacy {
        tx.execute_batch(
            "ALTER TABLE presets RENAME COLUMN payload TO js;
             ALTER TABLE presets ADD COLUMN artwork TEXT;",
        )?;
        let mut read = tx.prepare("SELECT id, js FROM presets WHERE id >= ?1 ORDER BY id LIMIT 1")?;
        let mut write = tx.prepare("UPDATE presets SET js = ?1, artwork = ?2 WHERE id = ?3")?;
        // Convert one row at a time to keep memory bounded on large databases.
        let mut next = i64::MIN;
        while let Some((id, payload)) = read.query_row([next], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        }).optional()? {
            let value: Value = serde_json::from_str(&payload)
                .map_err(|error| rusqlite::Error::FromSqlConversionFailure(1, rusqlite::types::Type::Text, Box::new(error)))?;
            let script = legacy_script(
                value["css"].as_str().unwrap_or_default(),
                value["js"].as_str().unwrap_or_default(),
                value["replaceStyles"].as_bool().unwrap_or_default(),
                &value["replacements"],
            );
            write.execute(params![script, value["artwork"].as_str(), id])?;
            let Some(after) = id.checked_add(1) else { break };
            next = after;
        }
    }
    let has_cover: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('presets') WHERE name = 'cover_jpeg')",
        [],
        |row| row.get(0),
    )?;
    if !has_cover {
        tx.execute_batch("ALTER TABLE presets ADD COLUMN cover_jpeg BLOB;")?;
    }
    tx.commit()
}

fn legacy_script(css: &str, js: &str, replace_styles: bool, replacements: &Value) -> String {
    let has_replacements = replacements.as_array().is_some_and(|entries| !entries.is_empty());
    if css.is_empty() && !replace_styles && !has_replacements {
        return if js.trim().is_empty() { ";".to_string() } else { js.to_string() };
    }
    let mut script = String::new();
    script.push_str("(() => {\n");
    if !css.is_empty() {
        let css = json!(css);
        script.push_str(&format!(r#"  const style = document.createElement("style");
  style.id = "nihilist-style";
  style.textContent = {css};
  document.documentElement.append(style);
"#));
    }
    if replace_styles {
        script.push_str(r#"  const lockStyles = () => {
    document.querySelectorAll('link[rel~="stylesheet"]').forEach((link) => { link.disabled = true; });
    document.querySelectorAll("style:not(#nihilist-style)").forEach((style) => style.remove());
  };
  lockStyles();
  new MutationObserver(lockStyles).observe(document.documentElement, { childList: true, subtree: true });
"#);
    }
    if has_replacements {
        script.push_str(&format!("  const replacements = {replacements};\n"));
        script.push_str(r#"  const originalFetch = window.fetch.bind(window);
  window.fetch = (input, init) => {
    const url = typeof input === "string" ? input : input?.url || "";
    for (const replacement of replacements) {
      try {
        if (new RegExp(replacement.match).test(url)) {
          return Promise.resolve(new Response(replacement.body || "", {
            headers: { "content-type": replacement.type || "text/css" }
          }));
        }
      } catch {}
    }
    return originalFetch(input, init);
  };
"#);
    }
    script.push_str("})();\n");
    if let Some(comment) = js.strip_prefix("#!") {
        script.push_str("//");
        script.push_str(comment);
    } else {
        script.push_str(js);
    }
    script
}

fn seed(conn: &Connection) -> Result<(), String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let now = now();
    for (slug, host, name, legacy, description, colors, extra) in [
        ("alpenglow", "music.yandex.ru", "Альпенглоу", "Пресет Никиты", "Яндекс Музыка в оттенках горного заката.", ["#191209", "#292016", "#fff1d2", "#ffcb48"], ""),
        ("cinema", "*", "Кинотеатр", "Кинотеатр", "Тёмная палитра и алые акценты.", ["#16090d", "#271117", "#ffe4e7", "#ff6376"], "video{filter:contrast(1.08) saturate(1.12)}"),
        ("graphite", "*", "Graphite", "Graphite", "Графитовый интерфейс с синим акцентом.", ["#121823", "#202a3b", "#e7eefb", "#8eb4ff"], ""),
        ("focus", "*", "Фокус", "Фокус", "Светлая палитра с хвойными акцентами.", ["#eff6ef", "#dcebe1", "#182d21", "#246c46"], ""),
        ("mono", "*", "Монохром", "Монохром", "Чёрно-белые изображения и сиреневый акцент.", ["#19151e", "#292132", "#f7effa", "#d9b8ff"], "img,video{filter:grayscale(1)}"),
        ("architecture", "*", "Архитектура", "Архитектура", "Бетон, бумага и тёплый камень.", ["#f1ebe2", "#e4d9ca", "#302821", "#805032"], ""),
        ("ocean", "*", "Океан", "Океан", "Глубокий синий и морская пена.", ["#092331", "#103746", "#e3f7ff", "#72e0df"], ""),
        ("nature", "*", "Натура", "Натура", "Мягкая природная палитра.", ["#edf3e3", "#dde9d0", "#243321", "#426a29"], ""),
        ("neon", "*", "Неон", "Неон", "Ночной интерфейс с акцентом фуксии.", ["#120b25", "#25133e", "#f7eafd", "#ff87e2"], ""),
    ] {
        let [bg, surface, fg, accent] = colors;
        let css = format!("html,body{{background-color:{bg}!important;color:{fg}!important}}header,nav,aside,footer,[role=dialog],input,textarea,select{{background-color:{surface}!important;color:{fg}!important}}button{{color:{fg}!important}}a[href],:focus-visible{{color:{accent}!important;outline-color:{accent}!important}}{extra}");
        let artwork = format!("/art/{slug}.webp");
        let js = legacy_script(&css, "", false, &Value::Null);
        let changed = tx.execute(
            "UPDATE presets SET host=?1, name=?2, description=?3, js=?4, updated_at=?5, artwork=?7
             WHERE user_id IS NULL AND (name=?6 OR artwork=?7) AND (js<>?4 OR artwork IS NOT ?7)",
            params![host, name, description, js, now, legacy, artwork],
        ).map_err(|e| e.to_string())?;
        if changed == 0 {
            tx.execute(
                "INSERT INTO presets (user_id, host, name, description, is_public, js, created_at, updated_at, artwork)
                 SELECT NULL, ?1, ?2, ?3, 1, ?4, ?5, ?5, ?6 WHERE NOT EXISTS
                 (SELECT 1 FROM presets WHERE user_id IS NULL AND artwork=?6)",
                params![host, name, description, js, now, artwork],
            ).map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}

async fn artwork(Path(file): Path<String>) -> Response {
    let bytes: &[u8] = match file.as_str() {
        "alpenglow.webp" => include_bytes!("art/alpenglow.webp"),
        "alpenglow-portrait.webp" => include_bytes!("art/alpenglow-portrait.webp"),
        "cinema.webp" => include_bytes!("art/cinema.webp"),
        "cinema-feature.webp" => include_bytes!("art/cinema-feature.webp"),
        "cinema-portrait.webp" => include_bytes!("art/cinema-portrait.webp"),
        "graphite.webp" => include_bytes!("art/graphite.webp"),
        "graphite-portrait.webp" => include_bytes!("art/graphite-portrait.webp"),
        "focus.webp" => include_bytes!("art/focus.webp"),
        "focus-portrait.webp" => include_bytes!("art/focus-portrait.webp"),
        "mono.webp" => include_bytes!("art/mono.webp"),
        "mono-portrait.webp" => include_bytes!("art/mono-portrait.webp"),
        "architecture.webp" => include_bytes!("art/architecture.webp"),
        "ocean.webp" => include_bytes!("art/ocean.webp"),
        "nature.webp" => include_bytes!("art/nature.webp"),
        "neon.webp" => include_bytes!("art/neon.webp"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([(header::CONTENT_TYPE, "image/webp"), (header::CACHE_CONTROL, "public, max-age=86400")], bytes).into_response()
}

fn list_public(conn: &Connection, host: &str, q: &str, limit: i64) -> rusqlite::Result<Vec<Card>> {
    let like = if q.is_empty() { String::new() } else { like_contains(&q.to_lowercase()) };
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, p.host, p.name, p.description, p.is_public,
                CASE WHEN p.cover_jpeg IS NULL THEN p.artwork ELSE '/api/presets/' || p.id || '/cover' END
         FROM presets p
         WHERE p.is_public = 1
           AND (?1 = '*' OR p.host = ?1 OR p.host = '*')
           AND (?2 = '' OR unicode_lower(p.name) LIKE ?2 ESCAPE '\\' OR unicode_lower(p.description) LIKE ?2 ESCAPE '\\')
         ORDER BY (p.user_id IS NOT NULL AND p.artwork IS NULL AND p.cover_jpeg IS NULL), p.id LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![host, like, limit], map_card)?;
    rows.collect()
}

fn list_mine(conn: &Connection, user_id: i64) -> rusqlite::Result<Vec<Card>> {
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, p.host, p.name, p.description, p.is_public,
                CASE WHEN p.cover_jpeg IS NULL THEN p.artwork ELSE '/api/presets/' || p.id || '/cover' END
         FROM presets p
         WHERE p.user_id = ?1 ORDER BY p.updated_at DESC, p.id DESC",
    )?;
    let rows = stmt.query_map(params![user_id], map_card)?;
    rows.collect()
}

fn map_card(row: &rusqlite::Row<'_>) -> rusqlite::Result<Card> {
    Ok(Card {
        id: row.get(0)?,
        host: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        public: row.get::<_, i64>(4)? != 0,
        artwork: row.get(5)?,
    })
}

fn load_preset(conn: &Connection, id: i64, owner: Option<i64>) -> rusqlite::Result<Option<PresetOut>> {
    let row = conn
        .query_row(
            "SELECT p.host, p.name, p.description, p.is_public, p.js, p.user_id,
                    CASE WHEN p.cover_jpeg IS NULL THEN p.artwork ELSE '/api/presets/' || p.id || '/cover' END
             FROM presets p WHERE p.id = ?1",
            params![id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                ))
            },
        )
        .optional()?;
    let Some((host, name, description, public, js, user_id, artwork)) = row else {
        return Ok(None);
    };
    if public == 0 && (owner.is_none() || owner != user_id) {
        return Ok(None);
    }
    Ok(Some(PresetOut {
        id,
        host,
        name,
        description,
        public: public != 0,
        artwork,
        js,
    }))
}

fn load_cover(conn: &Connection, id: i64, owner: Option<i64>) -> rusqlite::Result<Option<Vec<u8>>> {
    conn.query_row(
        "SELECT cover_jpeg FROM presets
         WHERE id = ?1 AND cover_jpeg IS NOT NULL AND (is_public = 1 OR user_id = ?2)",
        params![id, owner],
        |row| row.get(0),
    ).optional()
}

fn preset_cover(conn: &Connection, owner: Option<i64>, input: &PresetIn) -> Result<Option<Vec<u8>>, String> {
    match (&input.cover_jpeg, input.cover_from) {
        (Some(encoded), None) => {
            if encoded.len() > MAX_COVER.div_ceil(3) * 4 {
                return Err("cover".to_string());
            }
            let bytes = STANDARD.decode(encoded).map_err(|_| "cover".to_string())?;
            if bytes.len() > MAX_COVER || !bytes.starts_with(&[0xff, 0xd8, 0xff]) || !bytes.ends_with(&[0xff, 0xd9]) {
                return Err("cover".to_string());
            }
            Ok(Some(bytes))
        }
        (None, Some(id)) => load_cover(conn, id, owner).map_err(|error| error.to_string()),
        (None, None) => Ok(None),
        (Some(_), Some(_)) => Err("cover".to_string()),
    }
}

fn insert_preset(conn: &Connection, db_path: &str, user_id: Option<i64>, input: &PresetIn) -> Result<i64, String> {
    validate_preset(input)?;
    if db_bytes(db_path) > MAX_DB {
        return Err("storage is full".to_string());
    }
    if let Some(user_id) = user_id {
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM presets WHERE user_id = ?1", params![user_id], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        if count >= MAX_PRESETS {
            return Err("preset limit".to_string());
        }
    }
    let cover = preset_cover(conn, user_id, input)?;
    let now = now();
    conn.execute(
        "INSERT INTO presets (user_id, host, name, description, is_public, js, created_at, updated_at, cover_jpeg) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8)",
        params![user_id, input.host.trim(), input.name.trim(), clip(&input.description, 280), input.public as i64, input.js, now, cover],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

fn update_preset(conn: &Connection, db_path: &str, user_id: i64, id: i64, input: &PresetIn) -> Result<(), String> {
    validate_preset(input)?;
    if db_bytes(db_path) > MAX_DB {
        return Err("storage is full".to_string());
    }
    let cover = preset_cover(conn, Some(user_id), input)?;
    let changed = conn
        .execute(
            "UPDATE presets SET host=?1, name=?2, description=?3, is_public=?4, js=?5, updated_at=?6, cover_jpeg=COALESCE(?9, cover_jpeg) WHERE id=?7 AND user_id=?8",
            params![input.host.trim(), input.name.trim(), clip(&input.description, 280), input.public as i64, input.js, now(), id, user_id, cover],
        )
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        Err("missing".to_string())
    } else {
        Ok(())
    }
}

fn delete_owned(conn: &Connection, user_id: i64, id: i64) -> Result<(), String> {
    let changed = conn
        .execute("DELETE FROM presets WHERE id=?1 AND user_id=?2", params![id, user_id])
        .map_err(|e| e.to_string())?;
    if changed == 0 { Err("missing".to_string()) } else { Ok(()) }
}

fn validate_preset(input: &PresetIn) -> Result<(), String> {
    let name = input.name.trim();
    let host = input.host.trim();
    if name.is_empty() || name.chars().count() > MAX_PRESET_NAME {
        return Err("name".to_string());
    }
    if host.is_empty() || host.len() > 200 || !host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'*' | b':')) {
        return Err("host".to_string());
    }
    Ok(())
}

fn session_user(app: &App, headers: &HeaderMap) -> Option<User> {
    let token = cookie_value(headers, "nihilist_session")?;
    app.db(|conn| {
        conn.query_row(
            "SELECT u.id, u.name, u.email FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.token = ?1 AND s.expires_at > ?2",
            params![token, now()],
            |row| {
                Ok(User { id: row.get(0)?, name: row.get(1)?, email: row.get(2)? })
            },
        )
        .optional()
    })
    .ok()
    .flatten()
}

fn card_json(card: &Card) -> PresetCard {
    PresetCard {
        id: card.id,
        host: card.host.clone(),
        name: card.name.clone(),
        description: card.description.clone(),
        public: card.public,
        artwork: card.artwork.clone(),
    }
}

fn db_bytes(path: &str) -> u64 {
    ["", "-wal", "-shm"]
        .into_iter()
        .map(|suffix| std::fs::metadata(format!("{path}{suffix}")).map(|m| m.len()).unwrap_or(0))
        .sum()
}

fn like_contains(value: &str) -> String {
    let mut out = String::from('%');
    for ch in value.chars().take(80) {
        if ch == '%' || ch == '_' || ch == '\\' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('%');
    out
}

fn clip(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn random_hex(bytes: usize) -> Option<String> {
    let mut file = File::open("/dev/urandom").ok()?;
    let mut buf = vec![0u8; bytes];
    file.read_exact(&mut buf).ok()?;
    Some(buf.iter().map(|b| format!("{b:02x}")).collect())
}

fn preferred_lang(headers: &HeaderMap) -> &'static str {
    let Some(raw) = headers.get(header::ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()) else {
        return "ru";
    };
    let mut en = -1.0f32;
    let mut ru = -1.0f32;
    for part in raw.split(',') {
        let mut bits = part.split(';');
        let tag = bits.next().unwrap_or("").trim().to_ascii_lowercase();
        let mut q = 1.0f32;
        if let Some(extra) = bits.next() {
            if let Some(num) = extra.trim().strip_prefix("q=") {
                q = num.parse().unwrap_or(1.0);
            }
        }
        if tag.starts_with("en") {
            en = en.max(q);
        } else if tag.starts_with("ru") {
            ru = ru.max(q);
        }
    }
    if en > ru { "en" } else { "ru" }
}

fn norm_lang(lang: &str) -> Option<&str> {
    match lang {
        "ru" | "en" => Some(lang),
        _ => None,
    }
}

fn theme_of(headers: &HeaderMap) -> String {
    if cookie_value(headers, "theme").as_deref() == Some("dark") { "dark".to_string() } else { "light".to_string() }
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for item in raw.split(';') {
        let item = item.trim();
        let (key, value) = item.split_once('=')?;
        if key == name {
            return Some(value.to_string());
        }
    }
    None
}

fn cookie_str(name: &str, value: &str, max_age: i64, secure: bool, http_only: bool) -> String {
    let mut built = Cookie::build((name, value)).path("/");
    built = built.same_site(if secure { SameSite::None } else { SameSite::Lax });
    if secure {
        built = built.secure(true);
    }
    if http_only {
        built = built.http_only(true);
    }
    format!("{}; Max-Age={max_age}", built.build())
}

fn push_cookie(res: &mut Response, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        res.headers_mut().append(header::SET_COOKIE, value);
    }
}

fn is_fragment(headers: &HeaderMap) -> bool {
    headers.get("x-nihilist").and_then(|v| v.to_str().ok()) == Some("fragment")
}

fn same_site(headers: &HeaderMap) -> bool {
    matches!(headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()), Some("same-origin" | "none") | None)
}

fn api_csrf(headers: &HeaderMap) -> bool {
    if headers.get("x-nihilist").is_none() {
        return false;
    }
    if headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()).is_some_and(|s| s.starts_with("chrome-extension://")) {
        return true;
    }
    same_site(headers)
}

fn safe_back(back: &str, lang: &str) -> String {
    if back.starts_with('/') && !back.starts_with("//") && !back.contains('\\') && back.len() < 200 {
        back.to_string()
    } else {
        format!("/{lang}")
    }
}

fn redirect(loc: &str) -> Response {
    let mut res = StatusCode::SEE_OTHER.into_response();
    if let Ok(value) = HeaderValue::from_str(loc) {
        res.headers_mut().insert(header::LOCATION, value);
    }
    res
}

fn text(status: StatusCode, body: String) -> Response {
    (status, body).into_response()
}

fn json_err(status: StatusCode, error: &str) -> Response {
    (status, Json(json!({ "error": error }))).into_response()
}

fn server_err(err: String) -> Response {
    eprintln!("nihilist: {err}");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

fn esc(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn qenc(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn fnv(value: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in value.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

const LOGO: &str = r#"<span class="lockup"><svg class="mark" viewBox="200 100 590 320" aria-hidden="true"><g fill="currentColor"><path d="M225 404 413 134Q416 130 423 130H533L344 400Q342 404 338 404Z"/><path d="M460 392 494 343V228L533 174V286L656 111Q659 107 666 107H776L580 388Q577 392 571 392Z"/></g></svg><svg class="word" viewBox="92 445 790 95" role="img" aria-label="NIHILIST"><g fill="currentColor"><path d="M102 530 149 451H182L210 493 235 451H270L223 530H191L163 486 137 530Z"/><path d="M239 530 286 451H320L274 530Z"/><path d="M290 530 337 451H371L354 480H392L409 451H444L398 530H363L380 501H342L325 530Z"/><path d="M414 530 460 451H495L449 530Z"/><path d="M511 451H546L512 508H561L548 530H482Q466 530 472 516Z"/><path d="M561 530 608 451H642L596 530Z"/><path d="M755 451 743 472H687Q680 472 678 475L676 478Q674 481 680 481H713Q740 481 733 500L725 514Q715 530 693 530H613L625 509H686Q692 509 694 505L695 503Q697 500 691 500H658Q630 500 641 480L649 467Q659 451 685 451Z"/><path d="M768 451H868L855 473H824L790 530H756L789 473H755Z"/></g></svg></span>"#;
const PROFILE: &str = r#"<svg width="24" height="24" viewBox="0 0 24 24" aria-hidden="true"><g fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="9" r="2.8"/><path d="M5.7 18.4c.7-2.7 3.2-4.4 6.3-4.4s5.6 1.7 6.3 4.4"/></g></svg>"#;
const MOON: &str = r#"<svg class="theme-moon" width="24" height="24" viewBox="0 0 24 24" aria-hidden="true"><path d="M20.5 15.1A8.8 8.8 0 0 1 8.9 3.5a8.8 8.8 0 1 0 11.6 11.6Z" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/></svg>"#;
const SUN: &str = r#"<svg class="theme-sun" width="24" height="24" viewBox="0 0 24 24" aria-hidden="true"><g fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M4.93 4.93l1.42 1.42m11.3 11.3 1.42 1.42m0-14.14-1.42 1.42m-11.3 11.3-1.42 1.42"/></g></svg>"#;
const ICO_MUSIC: &str = r#"<svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M11 1h2v6.1l4.3-4.3 1.4 1.4L14.4 8.5H21v2h-6.6l4.3 4.3-1.4 1.4L13 11.8V19h-2v-7.2l-4.3 4.3-1.4-1.4 4.3-4.3H3v-2h6.6L5.3 4.2l1.4-1.4L11 7.1z"/></svg>"#;
// Icon24LogoVk from https://github.com/VKCOM/icons (MIT).
const ICO_VK: &str = r#"<svg width="24" height="24" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" fill-rule="evenodd" d="M4.265 4.265C3 5.531 3 7.567 3 11.64v.72c0 4.073 0 6.11 1.265 7.375S7.567 21 11.64 21h.72c4.073 0 6.11 0 7.375-1.265S21 16.433 21 12.36v-.72c0-4.073 0-6.11-1.265-7.375S16.433 3 12.36 3h-.72C7.567 3 5.53 3 4.265 4.265M6 8.5c.096 4.682 2.556 7.5 6.61 7.5h.235v-2.679c1.476.15 2.577 1.254 3.026 2.679H18c-.577-2.132-2.075-3.31-3.005-3.76.93-.558 2.246-1.908 2.556-3.74h-1.937c-.406 1.49-1.615 2.84-2.77 2.968V8.5h-1.968v5.197c-1.197-.3-2.759-1.757-2.823-5.197z"/></svg>"#;
const ICO_SPOTIFY: &str = r#"<svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zm4.1 13.1a.6.6 0 0 1-.8.2c-2.3-1.4-5.1-1.7-8.5-.9a.6.6 0 1 1-.3-1.2c3.7-.8 6.9-.5 9.4 1.1.3.2.4.5.2.8zm1.2-2.6a.7.7 0 0 1-1 .2c-2.6-1.6-6.6-2.1-9.7-1.1a.7.7 0 0 1-.4-1.4c3.5-1.1 8-.6 11 1.3.3.2.4.6.1 1zm.1-2.7C14.4 9 9.5 8.8 7 9.6a.8.8 0 1 1-.5-1.6c2.9-.9 8.3-.7 11.6 1.2a.8.8 0 0 1-.7 1.4z"/></svg>"#;
const ICO_TELEGRAM: &str = r#"<svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M20.5 4.5 3.7 11c-1.1.4-1.1 1.1-.2 1.4l4.3 1.3 1.7 5.1c.2.6.1.8.7.8.4 0 .6-.2.8-.4l2.4-2.3 4.4 3.2c.8.4 1.4.2 1.6-.8l2.9-13.4c.3-1.2-.4-1.7-1.8-1.4zM9.2 13.7l8.6-5.4c.4-.3.8-.1.5.2l-7.3 6.6-.3 3.1-1.5-4.5z"/></svg>"#;
const ICO_YOUTUBE: &str = r#"<svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M22 12.2s0-3.2-.4-4.6c-.2-.9-.9-1.6-1.8-1.8C18.2 5.4 12 5.4 12 5.4s-6.2 0-7.8.4c-.9.2-1.6.9-1.8 1.8C2 9 2 12.2 2 12.2s0 3.2.4 4.6c.2.9.9 1.6 1.8 1.8 1.6.4 7.8.4 7.8.4s6.2 0 7.8-.4c.9-.2 1.6-.9 1.8-1.8.4-1.4.4-4.6.4-4.6zM10 15.5v-6.6l5.2 3.3-5.2 3.3z"/></svg>"#;

const CSS: &str = include_str!("market.css");

const BOOT: &str = include_str!("market.js");
