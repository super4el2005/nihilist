//! NIHILIST marketplace. First response is server HTML, then the shell navigates
//! as a single page. The cabinet script is sent only to a signed-in browser.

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
use cookie::{Cookie, SameSite};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tower_http::timeout::TimeoutLayer;

const MAX_PAYLOAD: usize = 256 * 1024;
const MAX_PRESETS: i64 = 50;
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
    author: String,
    css: String,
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
    author: String,
}

#[derive(Serialize)]
struct PresetOut {
    id: i64,
    host: String,
    name: String,
    description: String,
    #[serde(rename = "public")]
    public: bool,
    author: String,
    css: String,
    js: String,
    #[serde(rename = "replaceStyles")]
    replace_styles: bool,
    replacements: Value,
}

#[derive(Deserialize)]
struct Replacement {
    #[serde(rename = "match")]
    pattern: String,
    #[serde(rename = "type", default = "css_type")]
    kind: String,
    #[serde(default)]
    body: String,
}

fn css_type() -> String {
    "text/css".to_string()
}

#[derive(Deserialize)]
struct PresetIn {
    name: String,
    host: String,
    #[serde(default)]
    description: String,
    #[serde(default = "yes")]
    public: bool,
    #[serde(default)]
    css: String,
    #[serde(default)]
    js: String,
    #[serde(default, rename = "replaceStyles")]
    replace_styles: bool,
    #[serde(default)]
    replacements: Vec<Replacement>,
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

#[derive(Deserialize, Default)]
struct MyForm {
    #[serde(default)]
    name: String,
    #[serde(default)]
    host: String,
    #[serde(default)]
    css: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    public: String,
    #[serde(default)]
    replace: String,
    #[serde(default)]
    delete_id: String,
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
    let base = std::env::var("PUBLIC_BASE_URL").unwrap_or_else(|_| "http://127.0.0.1:8080".to_string());
    let base = base.trim_end_matches('/').to_string();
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
        .route("/auth/callback", get(callback))
        .route("/api/me", get(api_me))
        .route("/api/presets", get(api_list).post(api_create))
        .route("/api/presets/{id}", get(api_one).put(api_update).delete(api_delete))
        .route("/{lang}", get(catalog))
        .route("/{lang}/my", get(my_page).post(my_post))
        .route("/{lang}/preset/{id}", get(preset_page))
        .route("/{lang}/login", get(login))
        .route("/{lang}/theme", get(theme_set))
        .route("/{lang}/logout", post(logout))
        .route("/{lang}/app/cabinet.js", get(cabinet))
        .layer(DefaultBodyLimit::max(MAX_PAYLOAD))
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

async fn root(State(app): State<App>, headers: HeaderMap) -> Response {
    let lang = cookie_value(&headers, "lang").filter(|v| v == "en" || v == "ru").unwrap_or_else(|| preferred_lang(&headers).to_string());
    let mut res = redirect(&format!("/{lang}"));
    push_cookie(&mut res, &cookie_str("lang", &lang, 31_536_000, app.inner.secure, false));
    res
}

async fn catalog(State(app): State<App>, Path(lang): Path<String>, Query(q): Query<CatalogQuery>, headers: HeaderMap) -> Response {
    let Some(lang) = norm_lang(&lang) else {
        return redirect("/ru");
    };
    let user = session_user(&app, &headers);
    let fragment = is_fragment(&headers);
    let platform = if q.platform.is_empty() { "music.yandex.ru" } else { q.platform.as_str() };
    let search = q.q.chars().take(80).collect::<String>();
    let key = format!("cat|{lang}|{}|{platform}|{search}|{fragment}", theme_of(&headers));
    if user.is_none() || fragment {
        if let Some(res) = cached(&app, &key, &headers, lang) {
            return res;
        }
    }
    let cards = match app.db(|conn| list_showcase(conn, platform, &search)) {
        Ok(cards) => cards,
        Err(err) => return server_err(err),
    };
    let main = render_catalog(lang, &search, platform, &cards);
    finish_public(&app, &key, lang, &theme_of(&headers), user.as_ref(), &main, fragment, &headers)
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
    finish_private(&app, lang, &theme_of(&headers), user.as_ref(), &main, fragment)
}

async fn my_post(State(app): State<App>, Path(lang): Path<String>, headers: HeaderMap, Form(form): Form<MyForm>) -> Response {
    let Some(lang) = norm_lang(&lang) else {
        return redirect("/ru");
    };
    if !same_site(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(user) = session_user(&app, &headers) else {
        return redirect(&format!("/{lang}/login"));
    };
    let result = if let Ok(id) = form.delete_id.parse::<i64>() {
        app.db(|conn| delete_owned(conn, user.id, id))
    } else {
        let input = PresetIn {
            name: form.name,
            host: if form.host.is_empty() { "*".to_string() } else { form.host },
            description: form.description,
            public: form.public == "on",
            css: form.css,
            js: String::new(),
            replace_styles: form.replace == "on",
            replacements: Vec::new(),
        };
        app.db(|conn| insert_preset(conn, &app.inner.db_path, Some(user.id), &input).map(|_| ()))
    };
    if let Err(err) = result {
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
        Ok(None) => return finish_private(&app, lang, &theme_of(&headers), user.as_ref(), &format!("<p>{}</p>", t(lang, "missing")), fragment),
        Err(err) => return server_err(err),
    };
    let main = render_preset(lang, &loaded);
    if user.is_none() && loaded.public {
        let key = format!("pre|{lang}|{}|{id}|{fragment}", theme_of(&headers));
        if let Some(res) = cached(&app, &key, &headers, lang) {
            return res;
        }
        return finish_public(&app, &key, lang, &theme_of(&headers), None, &main, fragment, &headers);
    }
    finish_private(&app, lang, &theme_of(&headers), user.as_ref(), &main, fragment)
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
        return finish_private(&app, lang, &theme_of(&headers), None, &main, is_fragment(&headers));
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

async fn cabinet(State(app): State<App>, Path(lang): Path<String>, headers: HeaderMap) -> Response {
    let Some(lang) = norm_lang(&lang) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if session_user(&app, &headers).is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut res = (
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        CABINET.replace("LANG", lang),
    )
        .into_response();
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    let _ = app;
    res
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
    match app.db(|conn| list_public(conn, &host, "")) {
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

fn finish_public(app: &App, key: &str, lang: &str, theme: &str, user: Option<&User>, main: &str, fragment: bool, headers: &HeaderMap) -> Response {
    let body = document(lang, theme, user, main, fragment);
    let gen = app.inner.generation.load(Ordering::Relaxed);
    let etag = format!("\"{gen:x}-{:x}\"", fnv(key));
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
        let mut res = StatusCode::NOT_MODIFIED.into_response();
        res.headers_mut().insert(header::ETAG, HeaderValue::from_str(&etag).unwrap_or(HeaderValue::from_static("\"0\"")));
        res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        return res;
    }
    let store = user.is_none() || fragment;
    if store {
        if let Ok(mut cache) = app.inner.cache.lock() {
            if let Some(pos) = cache.iter().position(|item| item.key == key) {
                cache.remove(pos);
            }
            cache.push_back(Cached { key: key.to_string(), etag: etag.clone(), body: body.clone() });
            while cache.len() > PAGE_CACHE {
                cache.pop_front();
            }
        }
    }
    html_response(lang, &body, Some(&etag), store)
}

fn finish_private(app: &App, lang: &str, theme: &str, user: Option<&User>, main: &str, fragment: bool) -> Response {
    let _ = app;
    html_response(lang, &document(lang, theme, user, main, fragment), None, false)
}

fn cached(app: &App, key: &str, headers: &HeaderMap, lang: &str) -> Option<Response> {
    let cache = app.inner.cache.lock().ok()?;
    let item = cache.iter().rev().find(|item| item.key == key)?;
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(item.etag.as_str()) {
        let mut res = StatusCode::NOT_MODIFIED.into_response();
        res.headers_mut().insert(header::ETAG, HeaderValue::from_str(&item.etag).ok()?);
        res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        return Some(res);
    }
    Some(html_response(lang, &item.body, Some(&item.etag), true))
}

fn html_response(lang: &str, body: &str, etag: Option<&str>, public: bool) -> Response {
    let mut res = Html(body.to_string()).into_response();
    let headers = res.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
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

fn document(lang: &str, theme: &str, user: Option<&User>, main: &str, fragment: bool) -> String {
    let title = format!("NIHILIST — {}", t(lang, "catalog"));
    if fragment {
        return format!("<main id=\"main\" data-title=\"{}\">{main}</main>", esc(&title));
    }
    let other = if lang == "en" { "ru" } else { "en" };
    let account = if let Some(user) = user {
        format!(
            "<span class=\"who\">{}</span><form method=\"post\" action=\"/{lang}/logout\"><button class=\"pill\" type=\"submit\">{}</button></form>",
            esc(&user.name),
            t(lang, "logout")
        )
    } else {
        format!("<a class=\"pill on\" href=\"/{lang}/login\"><span>{}</span></a>", t(lang, "login"))
    };
    let next_theme = if theme == "dark" { "light" } else { "dark" };
    let mine = if user.is_some() {
        format!("<a class=\"pill\" href=\"/{lang}/my\" data-spa><span>{}</span></a>", t(lang, "my"))
    } else {
        String::new()
    };
    format!(
        r#"<!doctype html>
<html lang="{lang}" data-theme="{theme}" data-user="{user_flag}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<link rel="stylesheet" href="https://fonts.bunny.net/css?family=manrope:600,700,800">
<style>{css}</style>
</head>
<body>
<header class="top">
  <a class="brand" href="/{lang}" data-spa>{logo}</a>
  <span class="div">/</span>
  <nav class="links">
    <a class="pill on" href="/{lang}" data-spa><span>{catalog}</span></a>
    {mine}
  </nav>
  <form class="search" data-spa action="/{lang}" method="get">
    <input type="search" name="q" placeholder="" aria-label="{search}">
    <button type="submit" aria-label="{search}">{search_ico}</button>
  </form>
  <a class="icon" href="/{lang}/theme?theme={next_theme}&amp;back=/{lang}" aria-label="{theme_label}">{moon}</a>
  <span class="div">/</span>
  <a class="lang" href="/{other}">{other_label}</a>
  {account}
</header>
<main id="main" data-title="{title_esc}">{main}</main>
<script>{boot}</script>
</body>
</html>"#,
        lang = lang,
        theme = theme,
        user_flag = if user.is_some() { "1" } else { "0" },
        title = esc(&title),
        title_esc = esc(&title),
        css = CSS,
        logo = LOGO,
        catalog = t(lang, "catalog"),
        mine = mine,
        search = t(lang, "search"),
        search_ico = SEARCH,
        next_theme = next_theme,
        theme_label = t(lang, "theme"),
        moon = MOON,
        other = other,
        other_label = other.to_uppercase(),
        account = account,
        main = main,
        boot = BOOT,
    )
}

fn render_catalog(lang: &str, q: &str, platform: &str, cards: &[Card]) -> String {
    let _ = q;
    let mut platforms = String::new();
    for (id, label, icon) in [
        ("music.yandex.ru", "Я.Музыка", ICO_MUSIC),
        ("vk.com", "VK", ICO_VK),
        ("open.spotify.com", "Spotify", ICO_SPOTIFY),
        ("web.telegram.org", "Telegram", ICO_TELEGRAM),
        ("www.youtube.com", "YouTube", ICO_YOUTUBE),
    ] {
        let on = if platform == id { " on" } else { "" };
        platforms.push_str(&format!(
            "<a class=\"plat{on}\" href=\"/{lang}?platform={id}\" data-spa><i>{icon}</i><b>{label}</b></a>",
            on = on,
            lang = lang,
            id = id,
            icon = icon,
            label = label,
        ));
    }
    let open = t(lang, "open");
    let mut hero = String::from("<div class=\"hero\">");
    let mut strip = String::new();
    for (i, card) in cards.iter().enumerate() {
        let _ = &card.css;
        let face = scene(i);
        let name = esc(&card.name);
        let action = if i == 1 { open } else { "→" };
        if i < 5 {
            hero.push_str(&format!(
                "<a class=\"shot\" href=\"/{lang}/preset/{id}\" data-spa>{face}<span class=\"shot-cap\"><b>{name}</b><em class=\"act\">{action}</em></span></a>",
                lang = lang,
                id = card.id,
                face = face,
                name = name,
                action = action,
            ));
        } else {
            strip.push_str(&format!(
                "<a class=\"tile s{n}\" href=\"/{lang}/preset/{id}\" data-spa><span class=\"tile-cap\"><b>{name}</b><em>→</em></span></a>",
                n = i,
                lang = lang,
                id = card.id,
                name = name,
            ));
        }
    }
    hero.push_str("</div>");
    let strip = if strip.is_empty() {
        String::new()
    } else {
        format!("<div class=\"strip-wrap\"><button type=\"button\" data-scroll=\"-280\" aria-label=\"prev\">‹</button><div class=\"strip\" id=\"strip\">{strip}</div><button type=\"button\" data-scroll=\"280\" aria-label=\"next\">›</button></div>")
    };
    let empty = if cards.is_empty() {
        format!("<p class=\"empty\">{}</p>", t(lang, "empty"))
    } else {
        String::new()
    };
    format!("<section class=\"platforms\">{platforms}</section>{hero}{strip}{empty}")
}

fn scene(index: usize) -> &'static str {
    match index % 9 {
        0 => r#"<div class="screen s0"><div class="win play"><div class="cover"></div><div class="rows"><i></i><i></i><i></i><i></i></div><b class="dot"></b></div></div>"#,
        1 => r#"<div class="screen s1"><div class="win cine"><div class="chrome"></div><div class="land"></div><div class="bar"></div><div class="thumbs"><i></i><i></i><i></i></div></div></div>"#,
        2 => r#"<div class="screen s2"><div class="win code"><div class="side"><i></i><i></i><i></i><i></i><i></i></div><div class="stage"></div></div></div>"#,
        3 => r#"<div class="screen s3"><div class="win find"><div class="q"></div><div class="mount"></div></div></div>"#,
        _ => r#"<div class="screen s4"><div class="win mono"><div class="bust"></div><div class="side"><i></i><i></i><i></i><i></i></div><b class="dot"></b></div></div>"#,
    }
}

fn render_my(lang: &str, user: &User, cards: &[Card]) -> String {
    let mut list = String::from("<div class=\"grid\">");
    for card in cards {
        list.push_str(&format!(
            "<article class=\"cell\"><b>{}</b><small>{}</small><form method=\"post\" action=\"/{lang}/my\"><input type=\"hidden\" name=\"delete_id\" value=\"{id}\"><button class=\"pill\" type=\"submit\">{del}</button></form></article>",
            esc(&card.name),
            esc(&card.host),
            lang = lang,
            id = card.id,
            del = t(lang, "delete"),
        ));
    }
    if cards.is_empty() {
        list.push_str(&format!("<p>{}</p>", t(lang, "empty")));
    }
    list.push_str("</div>");
    format!(
        r#"<section class="cabinet">
<h1>{hello}, {name}</h1>
<p class="lead">{lead}</p>
<form class="editor" method="post" action="/{lang}/my" data-cab>
  <label>{name_l}<input name="name" maxlength="80" required></label>
  <label>{host_l}<input name="host" value="*" maxlength="200"></label>
  <label>{desc_l}<input name="description" maxlength="280"></label>
  <label>CSS<textarea name="css"></textarea></label>
  <label class="check"><input type="checkbox" name="replace" value="on" checked> {replace}</label>
  <label class="check"><input type="checkbox" name="public" value="on" checked> {public_l}</label>
  <button class="pill on" type="submit">{save}</button>
</form>
<pre id="prompt-text" hidden>{prompt}</pre>
<button class="pill" type="button" data-copy="prompt-text">{copy}</button>
{list}
</section>"#,
        hello = t(lang, "hello"),
        name = esc(&user.name),
        lead = t(lang, "lead"),
        name_l = t(lang, "name"),
        host_l = t(lang, "host"),
        desc_l = t(lang, "description"),
        replace = t(lang, "replace"),
        public_l = t(lang, "public"),
        save = t(lang, "save"),
        prompt = esc(&agent_prompt(lang)),
        copy = t(lang, "copy"),
        list = list,
    )
}

fn render_preset(lang: &str, preset: &PresetOut) -> String {
    format!(
        r#"<article class="detail">
<h1>{}</h1>
<p class="lead">{} · {}</p>
<p>{}</p>
<pre>{}</pre>
</article>"#,
        esc(&preset.name),
        esc(&preset.host),
        esc(if preset.author.is_empty() { "NIHILIST" } else { preset.author.as_str() }),
        esc(&blurb(lang, &preset.name, &preset.description)),
        esc(&preset.css)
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
            "Пресет Никиты" => "Warm full restyle for Yandex Music.".to_string(),
            "Кинотеатр" => "Letterboxed cinema look for any site.".to_string(),
            "Graphite" => "Dark graphite interface.".to_string(),
            "Фокус" => "Drops side chrome and leaves the page in green.".to_string(),
            "Монохром" => "Monochrome replacement for any site.".to_string(),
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

fn agent_prompt(lang: &str) -> String {
    let url = "https://github.com/super4el2005/nihilist/releases/latest/download/bridge.rs";
    if lang == "en" {
        format!(
            "You connect the NIHILIST bridge and build a preset that fully replaces the open site's frontend.\n1. Download {url}\n2. Build without Cargo: rustc --edition 2021 bridge.rs -C opt-level=3 -o bridge\n3. Run ./bridge --port 3920 and connect it as an MCP stdio server.\n4. If that port is busy, bind a free port on 127.0.0.1, start the bridge there, and tell the person which number to type in the extension before Connect MCP.\n5. Wait until the extension is connected.\n6. Call snapshot. Write CSS that replaces the look. Set replaceStyles true for a full replacement.\n7. Call apply, then save_preset with a name, the open host, and public true."
        )
    } else {
        format!(
            "Ты подключаешь NIHILIST bridge и делаешь пресет, который полностью заменяет фронтенд открытого сайта.\n1. Скачай {url}\n2. Собери без Cargo: rustc --edition 2021 bridge.rs -C opt-level=3 -o bridge\n3. Запусти ./bridge --port 3920 и подключи его как MCP-сервер по stdio.\n4. Если порт занят, сам займи свободный порт на 127.0.0.1 и напиши человеку, какой номер вписать в расширение перед «Подключить MCP».\n5. Дождись подключения расширения.\n6. Вызови snapshot. Собери CSS, который заменяет внешний вид. Для полной замены поставь replaceStyles true.\n7. Вызови apply, затем save_preset с именем, host открытой вкладки и public true."
        )
    }
}

fn t(lang: &str, key: &str) -> &'static str {
    let en = lang == "en";
    match key {
        "catalog" => if en { "Catalog" } else { "Каталог" },
        "my" => if en { "My presets" } else { "Мои пресеты" },
        "login" => if en { "Sign in" } else { "Войти" },
        "logout" => if en { "Sign out" } else { "Выйти" },
        "search" => if en { "Search" } else { "Поиск" },
        "theme" => if en { "Theme" } else { "Тема" },
        "open" => if en { "Open" } else { "Открыть" },
        "all" => if en { "All" } else { "Все" },
        "more" => if en { "All presets" } else { "Все пресеты" },
        "results" => if en { "Results" } else { "Результаты" },
        "hello" => if en { "Hello" } else { "Привет" },
        "lead" => if en { "A preset replaces the frontend of the site you open in the extension." } else { "Пресет заменяет фронтенд сайта, который вы открыли в расширении." },
        "name" => if en { "Name" } else { "Название" },
        "host" => if en { "Site host, or *" } else { "Хост сайта или *" },
        "description" => if en { "Description" } else { "Описание" },
        "replace" => if en { "Replace the site CSS" } else { "Заменить CSS сайта" },
        "public" => if en { "Show in the catalog" } else { "Показать в каталоге" },
        "save" => if en { "Save" } else { "Сохранить" },
        "copy" => if en { "Copy prompt" } else { "Скопировать промпт" },
        "delete" => if en { "Delete" } else { "Удалить" },
        "empty" => if en { "No presets yet." } else { "Пресетов пока нет." },
        "missing" => if en { "Preset not found." } else { "Пресет не найден." },
        "oauth_missing" => if en { "Yandex sign-in needs YANDEX_CLIENT_ID and YANDEX_CLIENT_SECRET on the server." } else { "Вход через Яндекс заработает, когда на сервере будут YANDEX_CLIENT_ID и YANDEX_CLIENT_SECRET." },
        _ => "",
    }
}

fn open_db(path: &str) -> Result<Connection, String> {
    if let Some(parent) = FsPath::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let conn = Connection::open(path).map_err(|e| e.to_string())?;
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
            payload TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS presets_public_host ON presets(is_public, host);
        CREATE INDEX IF NOT EXISTS presets_user ON presets(user_id);
        CREATE INDEX IF NOT EXISTS users_yandex ON users(yandex_id);",
    )
    .map_err(|e| e.to_string())?;
    seed(&conn)?;
    Ok(conn)
}

fn seed(conn: &Connection) -> Result<(), String> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM presets", [], |row| row.get(0)).map_err(|e| e.to_string())?;
    if count > 0 {
        return Ok(());
    }
    let now = now();
    let rows = [
        ("music.yandex.ru", "Пресет Никиты", "Тёплый плеер для Яндекс Музыки.", SEED_GOLD),
        ("*", "Кинотеатр", "Кадр, красный свет, без боковых панелей.", SEED_CINEMA),
        ("*", "Graphite", "Графит и синий акцент.", SEED_GRAPHITE),
        ("*", "Фокус", "Оставляет содержание и убирает шум.", SEED_FOCUS),
        ("*", "Монохром", "Чёрно-белый фронтенд для любого сайта.", SEED_MONO),
        ("*", "Архитектура", "Камень, бумага, чёткая сетка.", SEED_STONE),
        ("*", "Океан", "Глубокая вода.", SEED_SEA),
        ("*", "Натура", "Лист и земля.", SEED_LEAF),
        ("*", "Неон", "Ночной город.", SEED_NEON),
    ];
    for (host, name, description, css) in rows {
        let payload = json!({ "css": css, "js": "", "replaceStyles": true, "replacements": [] }).to_string();
        conn.execute(
            "INSERT INTO presets (user_id, host, name, description, is_public, payload, created_at, updated_at) VALUES (NULL, ?1, ?2, ?3, 1, ?4, ?5, ?5)",
            params![host, name, description, payload, now],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn list_public(conn: &Connection, host: &str, q: &str) -> rusqlite::Result<Vec<Card>> {
    let like = if q.is_empty() { String::new() } else { like_contains(q) };
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, p.host, p.name, p.description, p.is_public, COALESCE(u.name, '')
         FROM presets p LEFT JOIN users u ON u.id = p.user_id
         WHERE p.is_public = 1
           AND (?1 = '*' OR p.host = ?1 OR p.host = '*')
           AND (?2 = '' OR p.name LIKE ?2 ESCAPE '\\' OR p.description LIKE ?2 ESCAPE '\\')
         ORDER BY p.id LIMIT 200",
    )?;
    let rows = stmt.query_map(params![host, like], map_card)?;
    rows.collect()
}

fn list_mine(conn: &Connection, user_id: i64) -> rusqlite::Result<Vec<Card>> {
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, p.host, p.name, p.description, p.is_public, COALESCE(u.name, '')
         FROM presets p LEFT JOIN users u ON u.id = p.user_id
         WHERE p.user_id = ?1 ORDER BY p.updated_at DESC LIMIT 50",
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
        author: row.get(5)?,
        css: String::new(),
    })
}

fn list_showcase(conn: &Connection, host: &str, q: &str) -> rusqlite::Result<Vec<Card>> {
    let like = if q.is_empty() { String::new() } else { like_contains(q) };
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, p.host, p.name, p.description, p.is_public, COALESCE(u.name, ''),
                COALESCE(substr(json_extract(p.payload, '$.css'), 1, 2400), '')
         FROM presets p LEFT JOIN users u ON u.id = p.user_id
         WHERE p.is_public = 1
           AND (?1 = '*' OR p.host = ?1 OR p.host = '*')
           AND (?2 = '' OR p.name LIKE ?2 ESCAPE '\\' OR p.description LIKE ?2 ESCAPE '\\')
         ORDER BY p.id LIMIT 24",
    )?;
    let rows = stmt.query_map(params![host, like], |row| {
        let mut card = map_card(row)?;
        card.css = row.get(6)?;
        Ok(card)
    })?;
    rows.collect()
}

fn load_preset(conn: &Connection, id: i64, owner: Option<i64>) -> rusqlite::Result<Option<PresetOut>> {
    let row = conn
        .query_row(
            "SELECT p.host, p.name, p.description, p.is_public, p.payload, p.user_id, COALESCE(u.name, '')
             FROM presets p LEFT JOIN users u ON u.id = p.user_id WHERE p.id = ?1",
            params![id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, String>(6)?,
                ))
            },
        )
        .optional()?;
    let Some((host, name, description, public, payload, user_id, author)) = row else {
        return Ok(None);
    };
    if public == 0 && owner != user_id {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(&payload).unwrap_or(json!({}));
    Ok(Some(PresetOut {
        id,
        host,
        name,
        description,
        public: public != 0,
        author,
        css: value.get("css").and_then(Value::as_str).unwrap_or("").to_string(),
        js: value.get("js").and_then(Value::as_str).unwrap_or("").to_string(),
        replace_styles: value.get("replaceStyles").and_then(Value::as_bool).unwrap_or(false),
        replacements: value.get("replacements").cloned().unwrap_or(json!([])),
    }))
}

fn insert_preset(conn: &Connection, db_path: &str, user_id: Option<i64>, input: &PresetIn) -> Result<i64, String> {
    let payload = normalize(input)?;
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
    let now = now();
    conn.execute(
        "INSERT INTO presets (user_id, host, name, description, is_public, payload, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![user_id, input.host.trim(), input.name.trim(), clip(&input.description, 280), input.public as i64, payload, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

fn update_preset(conn: &Connection, db_path: &str, user_id: i64, id: i64, input: &PresetIn) -> Result<(), String> {
    let payload = normalize(input)?;
    if db_bytes(db_path) > MAX_DB {
        return Err("storage is full".to_string());
    }
    let changed = conn
        .execute(
            "UPDATE presets SET host=?1, name=?2, description=?3, is_public=?4, payload=?5, updated_at=?6 WHERE id=?7 AND user_id=?8",
            params![input.host.trim(), input.name.trim(), clip(&input.description, 280), input.public as i64, payload, now(), id, user_id],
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

fn normalize(input: &PresetIn) -> Result<String, String> {
    let name = input.name.trim();
    let host = input.host.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err("name".to_string());
    }
    if host.is_empty() || host.len() > 200 || !host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'*' | b':')) {
        return Err("host".to_string());
    }
    if input.replacements.len() > 32 {
        return Err("replacements".to_string());
    }
    let replacements: Vec<Value> = input
        .replacements
        .iter()
        .map(|item| {
            json!({
                "match": clip(&item.pattern, 200),
                "type": if item.kind.starts_with("text/") { item.kind.as_str() } else { "text/css" },
                "body": item.body,
            })
        })
        .collect();
    let payload = json!({
        "css": input.css,
        "js": input.js,
        "replaceStyles": input.replace_styles,
        "replacements": replacements,
    })
    .to_string();
    if payload.len() > MAX_PAYLOAD {
        return Err("payload".to_string());
    }
    Ok(payload)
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
        author: card.author.clone(),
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
const MOON: &str = r#"<svg width="18" height="18" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M14.5 2.5a9 9 0 1 0 7 14.2A8 8 0 0 1 14.5 2.5z"/></svg>"#;
const SEARCH: &str = r#"<svg width="18" height="18" viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" fill="none" stroke="currentColor" stroke-width="2"/><path d="M16 16.5 21 21" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>"#;
const ICO_MUSIC: &str = r#"<svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M11 1h2v6.1l4.3-4.3 1.4 1.4L14.4 8.5H21v2h-6.6l4.3 4.3-1.4 1.4L13 11.8V19h-2v-7.2l-4.3 4.3-1.4-1.4 4.3-4.3H3v-2h6.6L5.3 4.2l1.4-1.4L11 7.1z"/></svg>"#;
const ICO_VK: &str = r#"<svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M4 7h2.2c.2 2.4 1.2 3.8 2.2 4.4V7H11v7.2c1.6-.2 2.8-1.7 3.3-3.3l.8-3.9H17l-.7 3.4c-.6 2.6-2.2 4.6-4.3 5.2 2 .6 3.6 2.2 4.2 4.6h-2.4c-.5-1.6-1.7-2.8-3.4-3V20H8.4v-3.2C6.2 16.2 4.4 14 4 7z"/></svg>"#;
const ICO_SPOTIFY: &str = r#"<svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zm4.1 13.1a.6.6 0 0 1-.8.2c-2.3-1.4-5.1-1.7-8.5-.9a.6.6 0 1 1-.3-1.2c3.7-.8 6.9-.5 9.4 1.1.3.2.4.5.2.8zm1.2-2.6a.7.7 0 0 1-1 .2c-2.6-1.6-6.6-2.1-9.7-1.1a.7.7 0 0 1-.4-1.4c3.5-1.1 8-.6 11 1.3.3.2.4.6.1 1zm.1-2.7C14.4 9 9.5 8.8 7 9.6a.8.8 0 1 1-.5-1.6c2.9-.9 8.3-.7 11.6 1.2a.8.8 0 0 1-.7 1.4z"/></svg>"#;
const ICO_TELEGRAM: &str = r#"<svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M20.5 4.5 3.7 11c-1.1.4-1.1 1.1-.2 1.4l4.3 1.3 1.7 5.1c.2.6.1.8.7.8.4 0 .6-.2.8-.4l2.4-2.3 4.4 3.2c.8.4 1.4.2 1.6-.8l2.9-13.4c.3-1.2-.4-1.7-1.8-1.4zM9.2 13.7l8.6-5.4c.4-.3.8-.1.5.2l-7.3 6.6-.3 3.1-1.5-4.5z"/></svg>"#;
const ICO_YOUTUBE: &str = r#"<svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M22 12.2s0-3.2-.4-4.6c-.2-.9-.9-1.6-1.8-1.8C18.2 5.4 12 5.4 12 5.4s-6.2 0-7.8.4c-.9.2-1.6.9-1.8 1.8C2 9 2 12.2 2 12.2s0 3.2.4 4.6c.2.9.9 1.6 1.8 1.8 1.6.4 7.8.4 7.8.4s6.2 0 7.8-.4c.9-.2 1.6-.9 1.8-1.8.4-1.4.4-4.6.4-4.6zM10 15.5v-6.6l5.2 3.3-5.2 3.3z"/></svg>"#;
const SEED_GOLD: &str = "html,body{background:#1a1206!important;color:#f6e7c1!important}body *{font-family:Georgia,serif!important;border-color:#6b4b16!important}a,button{background:#e0a106!important;color:#1a1206!important}img,video{filter:sepia(.45) saturate(1.3)!important}header,nav,aside{background:#2a1c08!important}";
const SEED_CINEMA: &str = "html,body{background:#140206!important;color:#f4d7d7!important}body{box-shadow:inset 0 48px #070003,inset 0 -48px #070003!important}body *{font-family:Georgia,serif!important}a{color:#ffb4b4!important}img,video{filter:saturate(1.4) contrast(1.15)!important}aside,nav{display:none!important}";
const SEED_GRAPHITE: &str = "html,body{background:#121417!important;color:#d5dbe3!important}body *{font-family:ui-monospace,monospace!important;border-radius:0!important}a,button{background:#2f6bff!important;color:#fff!important}header,nav,aside,footer{background:#0c0e12!important}";
const SEED_FOCUS: &str = "html,body{background:#f3f7ef!important;color:#16301c!important}body *{font-family:Georgia,serif!important}aside,nav,[role=complementary],footer{display:none!important}a{color:#1f7a3a!important}img{filter:saturate(.8)!important}";
const SEED_MONO: &str = "html,body{background:#f4f4f4!important;color:#111!important}body *{font-family:Georgia,serif!important;border-radius:0!important}img,video,canvas{filter:grayscale(1) contrast(1.15)!important}a,button{background:#111!important;color:#fff!important}header,nav{background:#fff!important}";
const SEED_STONE: &str = "html,body{background:#e7e1d6!important;color:#2b2722!important}body *{font-family:Georgia,serif!important}a{color:#6d5a45!important}img{filter:sepia(.35)!important}header,nav{background:#d9d0c1!important}";
const SEED_SEA: &str = "html,body{background:#062033!important;color:#d5f1ff!important}body *{font-family:Georgia,serif!important}a,button{background:#1aa6c1!important;color:#04202a!important}img,video{filter:hue-rotate(160deg) saturate(1.2)!important}";
const SEED_LEAF: &str = "html,body{background:#e7f2df!important;color:#1d3a22!important}body *{font-family:Georgia,serif!important}a,button{background:#2f8f4e!important;color:#fff!important}img{filter:saturate(1.25)!important}";
const SEED_NEON: &str = "html,body{background:#070014!important;color:#f5e9ff!important}body *{font-family:ui-sans-serif,system-ui!important}a,button{background:#ff2bd6!important;color:#170014!important;box-shadow:0 0 18px #7cf8ff!important}img,video{filter:saturate(1.6) contrast(1.1)!important}";

const CSS: &str = r#"
:root{color-scheme:light;--bg:#fff;--fg:#111;--muted:#5e5e5e;--line:#111;--accent:#d6ff3f;--accent-fg:#111;--card:#f6f6f6}
html[data-theme=dark]{color-scheme:dark;--bg:#070707;--fg:#f4f4f4;--muted:#bdbdbd;--line:#2a2a2a;--accent:#2f6bff;--accent-fg:#fff;--card:#141414}
*{box-sizing:border-box}html,body{margin:0;background:var(--bg);color:var(--fg)}
body{font:15px/1.2 Manrope,"Avenir Next","Segoe UI",sans-serif;min-height:100vh}
a{color:inherit;text-decoration:none}button,input,textarea{font:inherit;color:inherit}
.top{display:flex;align-items:center;gap:12px;height:72px;padding:0 28px;position:sticky;top:0;background:var(--bg);z-index:5}
.lockup{display:flex;align-items:center;gap:8px;height:34px}
.mark{height:30px;width:auto;display:block}.word{height:15px;width:auto;display:block}
.div{font-weight:500;font-size:22px;line-height:1;opacity:.9}
.links{display:flex;gap:8px}
.pill{display:inline-flex;align-items:center;height:36px;padding:0 16px;border:1.5px solid var(--line);background:var(--bg);font-weight:800;font-size:15px;letter-spacing:-.03em;transform:skewX(-16deg);border-radius:3px;cursor:pointer}
.pill span{transform:skewX(16deg)}
.pill.on{background:var(--accent);color:var(--accent-fg);border-color:transparent}
.search{flex:1;display:flex;align-items:center;gap:8px;height:36px;border-bottom:1.5px solid var(--line);min-width:80px}
.search input{flex:1;width:100%;border:0;background:transparent;padding:0;outline:none}
.search button{border:0;background:transparent;padding:0 2px;cursor:pointer;display:grid}
.icon{width:28px;height:28px;display:grid;place-items:center}
.lang{font-weight:800;font-size:13px;letter-spacing:.04em}.who{font-weight:800}
.platforms{display:flex;gap:12px;padding:6px 28px 0;overflow:auto}
.plat{display:flex;align-items:center;gap:8px;height:48px;padding:0 18px;border:1.5px solid var(--line);background:var(--bg);font-weight:800;font-size:16px;white-space:nowrap;transform:skewX(-18deg);border-radius:2px}
.plat i,.plat b{transform:skewX(18deg);font-weight:800}
.plat i{width:18px;height:18px;display:grid}
.plat.on{background:var(--accent);color:var(--accent-fg);border-color:transparent}
.hero{display:flex;height:min(62vh,560px);padding:18px 24px 0;overflow:hidden}
.shot{position:relative;flex:1 1 0;min-width:0;margin-left:-2.4%;height:100%;border-radius:32px;overflow:hidden;transform:skewX(-8deg);background:#111;color:#fff;box-shadow:0 18px 40px rgba(0,0,0,.18)}
.shot:first-child{margin-left:0}
.shot:nth-child(1){z-index:1}.shot:nth-child(2){z-index:2}.shot:nth-child(3){z-index:3}.shot:nth-child(4){z-index:4}.shot:nth-child(5){z-index:5}
.screen{position:absolute;inset:0 0 62px 0;overflow:hidden}
.shot-cap{position:absolute;left:0;right:0;bottom:0;z-index:2;height:62px;display:flex;align-items:center;justify-content:flex-start;gap:12px;padding:0 22% 0 8%;background:#070707;color:#fff}
.shot-cap b,.shot-cap em{transform:skewX(8deg)}
.shot-cap b{font-size:clamp(16px,1.5vw,28px);font-weight:800;letter-spacing:-.04em;line-height:1}
.shot-cap em{font-style:normal;background:var(--accent);color:var(--accent-fg);min-width:34px;height:32px;padding:0 10px;display:grid;place-items:center;font-weight:800;font-size:16px}
.win{position:absolute;border-radius:16px;overflow:hidden;box-shadow:0 14px 30px rgba(0,0,0,.28)}
.s0{background:linear-gradient(155deg,#ffe566 0%,#ffb000 30%,#ff7a18 62%,#9a3412 100%)}
.s0 .play{left:9%;right:7%;top:7%;bottom:6%;background:#161616;display:grid;grid-template-columns:1.15fr .85fr;padding:8px;gap:8px}
.s0 .cover{border-radius:8px;background:linear-gradient(165deg,#f8e7b0,#e8943a 42%,#7c2d12 80%)}
.s0 .rows i{display:block;height:12%;margin:7% 6% 0;border-radius:4px;background:#2c2c2c}
.s0 .dot{position:absolute;left:12%;bottom:10%;width:28px;height:28px;border-radius:50%;background:#d6ff3f}
.s1{background:linear-gradient(160deg,#ff5a3c,#c8102e 55%,#5a0012)}
.s1 .cine{left:8%;right:6%;top:6%;bottom:5%;background:#f7f7f7}
.s1 .chrome{height:16%;background:#fff;box-shadow:inset 0 -1px #e5e5e5}
.s1 .land{height:42%;background:linear-gradient(180deg,#ffd27a 0%,#ef6b4a 38%,#1e4d86 70%,#0b1e33)}
.s1 .bar{height:7px;margin:7% 8% 0;border-radius:99px;background:#ececec;position:relative}
.s1 .bar:after{content:"";position:absolute;left:0;top:0;bottom:0;width:46%;border-radius:99px;background:#ff3b30}
.s1 .thumbs{display:flex;gap:6px;padding:7% 8% 0}
.s1 .thumbs i{flex:1;height:28px;border-radius:6px;background:linear-gradient(160deg,#444,#c45a3a)}
.s2{background:linear-gradient(155deg,#7ec8ff,#2f6bff 45%,#12306b)}
.s2 .code{left:8%;right:6%;top:8%;bottom:6%;background:#10141c;display:grid;grid-template-columns:.7fr 1.3fr}
.s2 .side{background:#0c1016;padding:10px 8px}
.s2 .side i{display:block;height:8px;margin:0 0 8px;border-radius:3px;background:#2f6bff}
.s2 .side i:nth-child(odd){width:70%;background:#243044}
.s2 .stage{margin:10px;border-radius:8px;background:linear-gradient(160deg,#d7dde6,#6d7c90 40%,#1c2430)}
.s3{background:linear-gradient(155deg,#b6ff7a,#16a34a 50%,#064e3b)}
.s3 .find{left:14%;right:12%;top:10%;bottom:8%;background:#f4f7f2}
.s3 .q{height:18%;margin:8%;border-radius:99px;background:#fff;box-shadow:0 0 0 1px #d9e4d4}
.s3 .mount{height:58%;margin:0 8%;border-radius:8px;background:linear-gradient(180deg,#e8eef2,#8fb9c9 35%,#2f6b4f 70%,#16331f)}
.s4{background:linear-gradient(155deg,#d9b8ff,#7c3aed 42%,#3b0764)}
.s4 .mono{left:10%;right:8%;top:7%;bottom:6%;background:#1a1024;display:grid;grid-template-columns:1fr .7fr;padding:8px}
.s4 .bust{border-radius:10px;background:radial-gradient(circle at 50% 35%,#f2f2f2,#6b6b6b 55%,#111)}
.s4 .side i{display:block;height:10px;margin:8px 6px;border-radius:3px;background:#3a2a55}
.s4 .dot{position:absolute;right:18%;bottom:12%;width:26px;height:26px;border-radius:50%;background:#c4b5fd}
.strip-wrap{display:flex;align-items:center;gap:10px;padding:16px 18px 28px}
.strip{display:flex;gap:14px;overflow:auto;scroll-behavior:smooth;flex:1}
.strip-wrap>button{width:34px;height:34px;border-radius:999px;border:1.5px solid var(--line);background:var(--bg);cursor:pointer;flex:none}
.tile{position:relative;flex:0 0 280px;height:112px;border-radius:18px;overflow:hidden;color:#fff}
.tile.s5{background:linear-gradient(120deg,#efe8dc,#8d8478 45%,#d5cfc3)}
.tile.s6{background:linear-gradient(120deg,#9fd6ea,#0e7490 40%,#083344)}
.tile.s7{background:linear-gradient(120deg,#d9f99d,#16a34a 50%,#14532d)}
.tile.s8{background:linear-gradient(120deg,#fb7185,#7c3aed 40%,#082f49)}
.tile-cap{position:absolute;left:10px;right:10px;bottom:10px;display:flex;align-items:center;justify-content:space-between;font-weight:800}
.tile-cap em{width:28px;height:28px;border-radius:999px;background:var(--accent);color:var(--accent-fg);display:grid;place-items:center;font-style:normal}
.empty{padding:24px 28px}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(220px,1fr));gap:12px}
.cell{border:2px solid var(--line);border-radius:16px;padding:14px;background:var(--card);display:grid;gap:6px}
.cell small,.lead{color:var(--muted)}
.cabinet,.detail,.login{padding:22px 18px 40px;display:grid;gap:12px;max-width:880px}
.editor{display:grid;gap:10px}.editor input,.editor textarea{width:100%;border:2px solid var(--line);background:var(--card);border-radius:12px;padding:10px}
.editor textarea{min-height:140px}.check{display:flex;gap:8px;align-items:center}
pre{white-space:pre-wrap;background:#111;color:#f4f4f4;border-radius:16px;padding:14px;overflow:auto}
.login{min-height:50vh;place-items:center;align-content:center}
@media(max-width:640px){.top{flex-wrap:wrap}.search{min-width:100%;order:5}.shot{flex-basis:200px;height:380px}}
"#;

const BOOT: &str = r#"
(() => {
  const go = async (url) => {
    const res = await fetch(url.pathname + url.search, { headers: { "x-nihilist": "fragment" }, credentials: "same-origin" });
    if (!res.ok) { location.href = url.pathname + url.search; return; }
    const html = await res.text();
    const doc = new DOMParser().parseFromString(html, "text/html");
    const next = doc.getElementById("main");
    const cur = document.getElementById("main");
    if (!next || !cur) { location.href = url.pathname + url.search; return; }
    cur.replaceWith(next);
    history.pushState({}, "", url.pathname + url.search);
    if (next.dataset.title) document.title = next.dataset.title;
    cabinet();
  };
  document.addEventListener("click", (event) => {
    const scroll = event.target.closest("[data-scroll]");
    if (scroll) {
      const row = document.getElementById("strip");
      if (row) row.scrollBy({ left: Number(scroll.dataset.scroll), behavior: "smooth" });
      return;
    }
    const copy = event.target.closest("[data-copy]");
    if (copy) {
      const node = document.getElementById(copy.dataset.copy);
      if (node) navigator.clipboard.writeText(node.textContent || "");
      return;
    }
    const link = event.target.closest("a[data-spa]");
    if (!link || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    const url = new URL(link.href);
    if (url.origin !== location.origin) return;
    event.preventDefault();
    go(url);
  });
  document.addEventListener("submit", (event) => {
    const form = event.target;
    if (!form.matches || !form.matches("form[data-spa]")) return;
    event.preventDefault();
    const url = new URL(form.action, location.origin);
    new FormData(form).forEach((value, key) => url.searchParams.set(key, value));
    go(url);
  });
  addEventListener("popstate", () => go(new URL(location.href)));
  function cabinet() {
    const root = document.documentElement;
    if (root.dataset.user !== "1" || !location.pathname.endsWith("/my") || document.getElementById("cabinet-js")) return;
    const script = document.createElement("script");
    script.id = "cabinet-js";
    script.src = "/" + root.lang + "/app/cabinet.js";
    document.body.appendChild(script);
  }
  cabinet();
})();
"#;

const CABINET: &str = r#"
document.addEventListener("submit", async (event) => {
  const form = event.target;
  if (!form.matches || !form.matches("form[data-cab]")) return;
  event.preventDefault();
  const data = Object.fromEntries(new FormData(form));
  const res = await fetch("/api/presets", {
    method: "POST",
    credentials: "same-origin",
    headers: { "content-type": "application/json", "x-nihilist": "1" },
    body: JSON.stringify({
      name: data.name || "",
      host: data.host || "*",
      description: data.description || "",
      css: data.css || "",
      replaceStyles: data.replace === "on",
      public: data.public === "on"
    })
  });
  if (!res.ok) return;
  const html = await fetch(location.pathname, { headers: { "x-nihilist": "fragment" }, credentials: "same-origin" }).then((r) => r.text());
  const doc = new DOMParser().parseFromString(html, "text/html");
  const next = doc.getElementById("main");
  const cur = document.getElementById("main");
  if (next && cur) cur.replaceWith(next);
});
"#;
