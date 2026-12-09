use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::Uri;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use photo_core::{
    app_support_dir, ensure_thumbnail, fill_content_created, folder_tree, group_detail,
    groups_for_folder, list_folder_files, list_saved_scans,
    move_to_trash, open_store, rename_member, run_scan, FolderNode, FolderTag, LookalikeThresholds,
    MatchOptions, MemberKind, MemberView, Progress, ScanSummary, RenameError, ScanError, Store,
    StoreError, WalkError,
};
use rusqlite::{Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};

const DEFAULT_LISTEN_ADDR: &str = "127.0.0.1:17321";

#[derive(Clone)]
struct App {
    store: Arc<Mutex<Store>>,
    database: PathBuf,
    runs: Arc<Mutex<HashMap<i64, Arc<ScanRun>>>>,
    next_run_id: Arc<AtomicI64>,
}

struct ScanRun {
    stop: AtomicBool,
    progress: Mutex<Progress>,
    finished: AtomicBool,
    stopped: AtomicBool,
    error: Mutex<Option<String>>,
    scan_id: Mutex<Option<i64>>,
    options: MatchOptions,
}

struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: message.into(),
        }
    }

    fn not_found(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            message: message.into(),
        }
    }

    fn internal(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: message.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "message": self.message }))).into_response()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ScanMatchOptionsBody {
    match_names: bool,
    match_lookalikes: bool,
    structure_join: u16,
    color_soft: u16,
    structure_color_waive: u16,
}

impl Default for ScanMatchOptionsBody {
    fn default() -> Self {
        let options = MatchOptions::default();
        let t = options.lookalike;
        Self {
            match_names: options.match_names,
            match_lookalikes: options.match_lookalikes,
            structure_join: t.structure_join.into(),
            color_soft: t.color_soft.into(),
            structure_color_waive: t.structure_color_waive.into(),
        }
    }
}

impl ScanMatchOptionsBody {
    fn into_match_options(self) -> Result<MatchOptions, String> {
        if self.match_lookalikes {
            for (label, value) in [
                ("Structure join", self.structure_join),
                ("Color soft bar", self.color_soft),
                ("Structure color-waive", self.structure_color_waive),
            ] {
                if value > 100 {
                    return Err(format!("{label} must be between 0 and 100 (got {value})"));
                }
            }
            if self.structure_color_waive < self.structure_join {
                return Err(format!(
                    "Structure color-waive must be at least Structure join ({} < {})",
                    self.structure_color_waive, self.structure_join
                ));
            }
        }
        let options = MatchOptions {
            match_names: self.match_names,
            match_lookalikes: self.match_lookalikes,
            lookalike: LookalikeThresholds {
                structure_join: self.structure_join as u8,
                color_soft: self.color_soft as u8,
                structure_color_waive: self.structure_color_waive as u8,
            },
        };
        options.validate()?;
        Ok(options)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScanRequest {
    root: String,
    #[serde(flatten, default)]
    match_options: ScanMatchOptionsBody,
}

#[derive(Deserialize)]
struct ResolvedRequest {
    resolved: bool,
}

#[derive(Deserialize)]
struct CheckedRequest {
    checked: bool,
}

#[derive(Deserialize)]
struct NameRequest {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrashRequest {
    member_ids: Vec<i64>,
}

#[derive(Deserialize)]
struct FolderTrashRequest {
    paths: Vec<String>,
}

#[derive(serde::Serialize)]
struct FolderTrashError {
    path: String,
    message: String,
}

#[derive(serde::Serialize)]
struct FolderTrashResponse {
    trashed: Vec<String>,
    errors: Vec<FolderTrashError>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TrashErrorBody {
    member_id: i64,
    message: String,
}

#[derive(serde::Serialize)]
struct TrashResponse {
    trashed: Vec<i64>,
    errors: Vec<TrashErrorBody>,
}

struct MemberRow {
    path: PathBuf,
    checked: bool,
    group_id: i64,
    scan_id: i64,
}

fn main() {
    let addr = listen_addr();
    let database = database_path();
    let store = match open_store(&database) {
        Ok(store) => store,
        Err(err) => {
            eprintln!("photo-tool: {}", store_error_message(&err));
            std::process::exit(1);
        }
    };
    let app = App {
        store: Arc::new(Mutex::new(store)),
        database,
        runs: Arc::new(Mutex::new(HashMap::new())),
        next_run_id: Arc::new(AtomicI64::new(0)),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    runtime.block_on(async move {
        let listener = match tokio::net::TcpListener::bind(addr).await {
            Ok(listener) => listener,
            Err(err) => {
                eprintln!("photo-tool: {err}");
                std::process::exit(1);
            }
        };
        let bound = match listener.local_addr() {
            Ok(bound) => bound,
            Err(err) => {
                eprintln!("photo-tool: {err}");
                std::process::exit(1);
            }
        };
        println!("{bound}");
        let _ = io::stdout().flush();
        if should_open_browser() {
            open_browser(bound);
        }
        let server = axum::serve(listener, router(app));
        if let Err(err) = server.await {
            eprintln!("photo-tool: {err}");
            std::process::exit(1);
        }
    });
}

fn listen_addr() -> SocketAddr {
    let text = std::env::var("PHOTO_TOOL_BIND").unwrap_or_else(|_| DEFAULT_LISTEN_ADDR.to_string());
    match text.parse() {
        Ok(addr) => addr,
        Err(err) => {
            eprintln!("photo-tool: invalid listen address {text}: {err}");
            std::process::exit(1);
        }
    }
}

fn database_path() -> PathBuf {
    match std::env::var("PHOTO_TOOL_DB") {
        Ok(path) => PathBuf::from(path),
        Err(_) => app_support_dir().join("photo-tool.sqlite"),
    }
}

fn should_open_browser() -> bool {
    browser_enabled(std::env::var("PHOTO_TOOL_OPEN").ok().as_deref())
}

fn browser_enabled(value: Option<&str>) -> bool {
    value != Some("0")
}

fn open_browser(addr: SocketAddr) {
    let url = format!("http://{addr}/");
    let _ = Command::new("open").arg(url).spawn();
}

fn router(app: App) -> Router {
    Router::new()
        .route("/api/settings", get(settings))
        .route("/api/pick-folder", post(pick_folder))
        .route("/api/scans", get(list_scans).post(create_scan))
        .route("/api/scans/:scan_id/folders", get(scan_folders))
        .route("/api/runs/stop", post(stop_running_scans))
        .route("/api/runs/:run_id", get(run_progress))
        .route("/api/runs/:run_id/stop", post(stop_run))
        .route("/api/folders/:folder_id/resolved", post(post_resolved))
        .route("/api/folders/:folder_id/groups", get(folder_groups))
        .route("/api/folders/:folder_id/files", get(folder_files))
        .route("/api/folders/:folder_id/file/thumb", get(folder_file_thumb))
        .route(
            "/api/folders/:folder_id/file/preview",
            get(folder_file_preview),
        )
        .route("/api/folders/:folder_id/trash", post(trash_folder_files))
        .route("/api/groups/:group_id", get(group))
        .route("/api/groups/:group_id/trash", post(trash_group))
        .route("/api/members/:member_id/checked", post(post_checked))
        .route("/api/members/:member_id/name", post(post_name))
        .route("/api/members/:member_id/thumb", get(thumb))
        .route("/api/members/:member_id/preview", get(preview))
        .fallback(frontend)
        .with_state(app)
}

async fn pick_folder() -> Result<Json<Value>, ApiError> {
    let output = blocking(|| {
        Command::new("osascript")
            .arg("-e")
            .arg("tell application \"System Events\" to activate\nPOSIX path of (choose folder with prompt \"Choose a photo folder\")")
            .output()
            .map_err(|err| ApiError::bad_request(format!("could not open the folder dialog: {err}")))
    })
    .await?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("User canceled") || stderr.contains("-128") {
            return Ok(Json(json!({ "path": null })));
        }
        return Err(ApiError::bad_request(format!(
            "folder dialog failed: {}",
            stderr.trim()
        )));
    }
    let path = String::from_utf8_lossy(&output.stdout)
        .trim()
        .trim_end_matches('/')
        .to_string();
    if path.is_empty() {
        return Ok(Json(json!({ "path": null })));
    }
    Ok(Json(json!({ "path": path })))
}

async fn settings(State(app): State<App>) -> Result<Json<Value>, ApiError> {
    let store = Arc::clone(&app.store);
    let root = blocking(move || {
        let guard = store.lock().expect("store lock");
        Ok(guard
            .last_root()
            .map(|path| path.to_string_lossy().into_owned()))
    })
    .await?;
    Ok(Json(json!({ "lastRoot": root })))
}

async fn list_scans(State(app): State<App>) -> Result<Json<Value>, ApiError> {
    let store = Arc::clone(&app.store);
    let scans = blocking(move || {
        let guard = store.lock().expect("store lock");
        list_saved_scans(&guard).map_err(map_store)
    })
    .await?;
    Ok(Json(json!({ "scans": scans.into_iter().map(scan_summary_json).collect::<Vec<_>>() })))
}

fn scan_summary_json(summary: ScanSummary) -> Value {
    json!({
        "id": summary.id,
        "folderName": summary.folder_name,
        "finishedAtMs": summary.finished_at_ms,
        "root": summary.root.to_string_lossy(),
        "matchNames": summary.match_names,
        "matchLookalikes": summary.match_lookalikes,
        "structureJoin": summary.structure_join,
        "colorSoft": summary.color_soft,
        "structureColorWaive": summary.structure_color_waive,
    })
}

async fn create_scan(
    State(app): State<App>,
    Json(body): Json<ScanRequest>,
) -> Result<Json<Value>, ApiError> {
    let options = body
        .match_options
        .into_match_options()
        .map_err(ApiError::bad_request)?;
    let requested = PathBuf::from(&body.root);
    let canonical = fs::canonicalize(&requested)
        .map_err(|err| ApiError::bad_request(format!("{}: {err}", requested.display())))?;
    let store = Arc::clone(&app.store);
    let root = canonical.clone();
    blocking(move || {
        let guard = store.lock().expect("store lock");
        guard.set_last_root(&root).map_err(map_store)
    })
    .await?;

    let run_id = app.next_run_id.fetch_add(1, Ordering::SeqCst) + 1;
    let run = Arc::new(ScanRun {
        stop: AtomicBool::new(false),
        progress: Mutex::new(Progress {
            skip_naming: !options.match_names,
            skip_lookalikes: !options.match_lookalikes,
            ..Progress::default()
        }),
        finished: AtomicBool::new(false),
        stopped: AtomicBool::new(false),
        error: Mutex::new(None),
        scan_id: Mutex::new(None),
        options,
    });
    app.runs
        .lock()
        .expect("run lock")
        .insert(run_id, Arc::clone(&run));

    let database = app.database.clone();
    let scan_root = canonical;
    std::thread::Builder::new()
        .name(format!("scan-run-{run_id}"))
        .spawn(move || run_scan_thread(database, scan_root, run))
        .map_err(|err| ApiError::internal(err.to_string()))?;

    Ok(Json(json!({ "runId": run_id })))
}

fn run_scan_thread(database: PathBuf, root: PathBuf, run: Arc<ScanRun>) {
    let store = match open_store(&database) {
        Ok(store) => store,
        Err(err) => {
            *run.error.lock().expect("scan error") = Some(store_error_message(&err));
            run.finished.store(true, Ordering::SeqCst);
            return;
        }
    };
    let options = run.options.clone();
    let progress = Arc::clone(&run);
    let outcome = run_scan(&store, &root, &options, &run.stop, move |update| {
        *progress.progress.lock().expect("progress lock") = update;
    });
    match outcome {
        Ok(outcome) => {
            if let Some(message) = &outcome.lookalike_unavailable {
                eprintln!("scan finished without lookalike matching: {message}");
            }
            run.stopped.store(outcome.stopped, Ordering::SeqCst);
            *run.scan_id.lock().expect("scan id lock") = Some(outcome.scan_id);
        }
        Err(err) => {
            let message = scan_error_message(&err);
            eprintln!("scan failed: {message}");
            *run.error.lock().expect("scan error") = Some(message);
        }
    }
    run.finished.store(true, Ordering::SeqCst);
}

async fn run_progress(
    State(app): State<App>,
    AxumPath(run_id): AxumPath<i64>,
) -> Result<Json<Value>, ApiError> {
    let run = app
        .runs
        .lock()
        .expect("run lock")
        .get(&run_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found(format!("unknown run {run_id}")))?;
    if let Some(message) = run.error.lock().expect("scan error").clone() {
        let progress = *run.progress.lock().expect("progress lock");
        return Ok(Json(progress_with_error(progress, message)));
    }
    let progress = *run.progress.lock().expect("progress lock");
    let stopped = run.stop.load(Ordering::SeqCst) || run.stopped.load(Ordering::SeqCst);
    let finished = run.finished.load(Ordering::SeqCst);
    let scan_id = run.scan_id.lock().expect("scan id lock").clone();
    Ok(Json(progress_json(
        progress,
        stopped,
        finished,
        if finished { scan_id } else { None },
    )))
}

async fn stop_running_scans(State(app): State<App>) -> StatusCode {
    let runs = app.runs.lock().expect("run lock");
    for run in runs.values() {
        run.stop.store(true, Ordering::SeqCst);
    }
    StatusCode::NO_CONTENT
}

async fn stop_run(
    State(app): State<App>,
    AxumPath(run_id): AxumPath<i64>,
) -> Result<StatusCode, ApiError> {
    if let Some(run) = app.runs.lock().expect("run lock").get(&run_id) {
        run.stop.store(true, Ordering::SeqCst);
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found(format!("unknown run {run_id}")))
    }
}

async fn scan_folders(
    State(app): State<App>,
    AxumPath(scan_id): AxumPath<i64>,
) -> Result<Json<Vec<Value>>, ApiError> {
    let store = Arc::clone(&app.store);
    let nodes = blocking(move || {
        let guard = store.lock().expect("store lock");
        folder_tree(&guard, scan_id).map_err(map_store)
    })
    .await?;
    Ok(Json(nodes.into_iter().map(folder_json).collect()))
}

async fn post_resolved(
    State(app): State<App>,
    AxumPath(folder_id): AxumPath<i64>,
    Json(body): Json<ResolvedRequest>,
) -> Result<StatusCode, ApiError> {
    let store = Arc::clone(&app.store);
    blocking(move || {
        let guard = store.lock().expect("store lock");
        guard
            .set_resolved(folder_id, body.resolved)
            .map_err(map_store)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn folder_groups(
    State(app): State<App>,
    AxumPath(folder_id): AxumPath<i64>,
) -> Result<Json<Vec<Value>>, ApiError> {
    let store = Arc::clone(&app.store);
    let groups = blocking(move || {
        let guard = store.lock().expect("store lock");
        groups_for_folder(&guard, folder_id).map_err(map_store)
    })
    .await?;
    Ok(Json(
        groups
            .into_iter()
            .map(|group| {
                json!({
                    "groupId": group.group_id,
                    "fileName": group.file_name,
                    "filesFromFolder": group.files_from_folder,
                    "copyCount": group.copy_count,
                    "thumbMemberId": group.thumb_member_id,
                })
            })
            .collect(),
    ))
}

async fn folder_files(
    State(app): State<App>,
    AxumPath(folder_id): AxumPath<i64>,
) -> Result<Json<Vec<Value>>, ApiError> {
    let store = Arc::clone(&app.store);
    let files = blocking(move || {
        let listed = {
            let guard = store.lock().expect("store lock");
            list_folder_files(&guard, folder_id).map_err(map_store)?
        };
        Ok(fill_content_created(listed))
    })
    .await?;
    Ok(Json(
        files
            .into_iter()
            .map(|file| {
                json!({
                    "name": file.name,
                    "relativePath": file.relative_path,
                    "contentCreated": file.content_created,
                    "memberId": file.member_id,
                    "groupId": file.group_id,
                    "groupCopyCount": file.group_copy_count,
                })
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct FilePathQuery {
    path: String,
}

struct ResolvedFolderFile {
    path: PathBuf,
    scan_id: i64,
}

async fn folder_file_thumb(
    State(app): State<App>,
    AxumPath(folder_id): AxumPath<i64>,
    Query(query): Query<FilePathQuery>,
) -> Result<Response, ApiError> {
    let database = app.database.clone();
    let store = Arc::clone(&app.store);
    let relative_path = query.path;
    let (resolved, member_id) = blocking(move || {
        let _guard = store.lock().expect("store lock");
        let resolved = resolve_folder_file(&database, folder_id, &relative_path)?;
        let member_id = member_id_at(&database, resolved.scan_id, &resolved.path)?;
        Ok((resolved, member_id))
    })
    .await?;
    let database = app.database.clone();
    let (bytes, content_type) = blocking(move || {
        if let Some(member_id) = member_id {
            let thumb = ensure_thumbnail(&database, resolved.scan_id, member_id, &resolved.path)
                .map_err(|err| ApiError::not_found(scan_error_message(&err)))?;
            let content_type = content_type_for(&thumb);
            return Ok((read_file(&thumb)?, content_type));
        }
        if !browser_shows_image(&resolved.path) {
            return Err(ApiError::not_found("no thumbnail for this file"));
        }
        let content_type = content_type_for(&resolved.path);
        Ok((read_file(&resolved.path)?, content_type))
    })
    .await?;
    Ok(bytes_response(bytes, content_type))
}

async fn folder_file_preview(
    State(app): State<App>,
    headers: HeaderMap,
    AxumPath(folder_id): AxumPath<i64>,
    Query(query): Query<FilePathQuery>,
) -> Result<Response, ApiError> {
    let database = app.database.clone();
    let store = Arc::clone(&app.store);
    let relative_path = query.path;
    let (path, content_type) = blocking(move || {
        let _guard = store.lock().expect("store lock");
        let path = file_in_folder(&database, folder_id, &relative_path)?;
        let content_type = content_type_for(&path);
        Ok((path, content_type))
    })
    .await?;
    if is_video_file(&path) {
        return stream_file(path, content_type, headers.get(header::RANGE)).await;
    }
    let bytes = blocking(move || read_file(&path)).await?;
    Ok(bytes_response(bytes, content_type))
}

fn file_in_folder(
    database: &Path,
    folder_id: i64,
    relative_path: &str,
) -> Result<PathBuf, ApiError> {
    Ok(resolve_folder_file(database, folder_id, relative_path)?.path)
}

fn resolve_folder_file(
    database: &Path,
    folder_id: i64,
    relative_path: &str,
) -> Result<ResolvedFolderFile, ApiError> {
    if !stays_in_folder(relative_path) {
        return Err(ApiError::not_found("file is outside the folder"));
    }
    let conn = open_sql(database)?;
    let folder = conn
        .query_row(
            "SELECT scan_id, rel_path FROM folder WHERE id = ?1",
            [folder_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|err| ApiError::internal(err.to_string()))?;
    let Some((scan_id, rel_path)) = folder else {
        return Err(ApiError::not_found(format!("unknown folder {folder_id}")));
    };
    let root = conn
        .query_row(
            "SELECT root FROM scan WHERE id = ?1",
            [scan_id],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|err| ApiError::internal(err.to_string()))?;
    let Some(root) = root else {
        return Err(ApiError::not_found(format!("unknown scan {scan_id}")));
    };
    let root = PathBuf::from(root);
    let path = root.join(relative_path);
    let parent = path
        .parent()
        .ok_or_else(|| ApiError::not_found("file is outside the folder"))?;
    if relative_to_root(&root, parent).as_deref() != Some(rel_path.as_str()) {
        return Err(ApiError::not_found("file is outside the folder"));
    }
    let regular = fs::symlink_metadata(&path)
        .map(|meta| meta.file_type().is_file())
        .unwrap_or(false);
    if !regular {
        return Err(ApiError::not_found(format!("missing {}", path.display())));
    }
    Ok(ResolvedFolderFile { path, scan_id })
}

fn stays_in_folder(relative_path: &str) -> bool {
    if relative_path.is_empty() || relative_path.starts_with('/') || relative_path.contains('\\') {
        return false;
    }
    let mut seen = false;
    for component in Path::new(relative_path).components() {
        if !matches!(component, Component::Normal(_)) {
            return false;
        }
        seen = true;
    }
    seen
}

fn relative_to_root(root: &Path, path: &Path) -> Option<String> {
    if path == root {
        return Some(String::new());
    }
    let relative = path.strip_prefix(root).ok()?;
    if relative
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return None;
    }
    Some(
        relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

fn member_id_at(database: &Path, scan_id: i64, path: &Path) -> Result<Option<i64>, ApiError> {
    let conn = open_sql(database)?;
    let path_text = path.to_string_lossy().into_owned();
    conn.query_row(
        "SELECT m.id
         FROM group_member m
         JOIN duplicate_group g ON g.id = m.group_id
         WHERE g.scan_id = ?1 AND m.path = ?2",
        (scan_id, path_text),
        |row| row.get(0),
    )
    .optional()
    .map_err(|err| ApiError::internal(err.to_string()))
}

fn browser_shows_image(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .as_deref(),
        Some("jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp")
    )
}

async fn group(
    State(app): State<App>,
    AxumPath(group_id): AxumPath<i64>,
) -> Result<Json<Value>, ApiError> {
    let store = Arc::clone(&app.store);
    let detail = blocking(move || {
        let guard = store.lock().expect("store lock");
        group_detail(&guard, group_id).map_err(map_store)
    })
    .await?;
    Ok(Json(group_json(detail)))
}

async fn post_name(
    State(app): State<App>,
    AxumPath(member_id): AxumPath<i64>,
    Json(body): Json<NameRequest>,
) -> Result<Json<Value>, ApiError> {
    let store = Arc::clone(&app.store);
    let name = body.name;
    let relative_path = blocking(move || {
        let guard = store.lock().expect("store lock");
        rename_member(&guard, member_id, &name).map_err(map_rename)
    })
    .await?;
    Ok(Json(json!({ "relativePath": relative_path })))
}

async fn post_checked(
    State(app): State<App>,
    AxumPath(member_id): AxumPath<i64>,
    Json(body): Json<CheckedRequest>,
) -> Result<StatusCode, ApiError> {
    let store = Arc::clone(&app.store);
    blocking(move || {
        let guard = store.lock().expect("store lock");
        guard
            .set_checked(member_id, body.checked)
            .map_err(map_store)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn trash_folder_files(
    State(app): State<App>,
    AxumPath(folder_id): AxumPath<i64>,
    Json(body): Json<FolderTrashRequest>,
) -> Result<Json<FolderTrashResponse>, ApiError> {
    let store = Arc::clone(&app.store);
    let database = app.database.clone();
    blocking(move || {
        let _guard = store.lock().expect("store lock");
        trash_loose_paths(&database, folder_id, &body.paths)
    })
    .await
    .map(Json)
}

fn trash_loose_paths(
    database: &Path,
    folder_id: i64,
    paths: &[String],
) -> Result<FolderTrashResponse, ApiError> {
    let mut trashed = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        match file_in_folder(database, folder_id, path) {
            Ok(absolute) => {
                let outcome = move_to_trash(std::slice::from_ref(&absolute));
                let outcome = &outcome[0];
                if outcome.trashed {
                    trashed.push(path.clone());
                } else {
                    let message = outcome
                        .message
                        .clone()
                        .unwrap_or_else(|| "trash failed".to_string());
                    errors.push(FolderTrashError {
                        path: path.clone(),
                        message,
                    });
                }
            }
            Err(err) => errors.push(FolderTrashError {
                path: path.clone(),
                message: err.message,
            }),
        }
    }
    Ok(FolderTrashResponse { trashed, errors })
}

async fn trash_group(
    State(app): State<App>,
    AxumPath(group_id): AxumPath<i64>,
    Json(body): Json<TrashRequest>,
) -> Result<Json<TrashResponse>, ApiError> {
    let store = Arc::clone(&app.store);
    let database = app.database.clone();
    blocking(move || {
        let _guard = store.lock().expect("store lock");
        trash_checked_members(&database, group_id, &body.member_ids)
    })
    .await
    .map(Json)
}

async fn thumb(
    State(app): State<App>,
    AxumPath(member_id): AxumPath<i64>,
) -> Result<Response, ApiError> {
    let database = app.database.clone();
    let store = Arc::clone(&app.store);
    let (path, scan_id) = blocking(move || {
        let _guard = store.lock().expect("store lock");
        member_location(&database, member_id)
    })
    .await?;
    let database = app.database.clone();
    let (bytes, content_type) = blocking(move || {
        let thumb = ensure_thumbnail(&database, scan_id, member_id, &path)
            .map_err(|err| ApiError::not_found(scan_error_message(&err)))?;
        let content_type = content_type_for(&thumb);
        let bytes = read_file(&thumb)?;
        Ok((bytes, content_type))
    })
    .await?;
    Ok(bytes_response(bytes, content_type))
}

async fn preview(
    State(app): State<App>,
    headers: HeaderMap,
    AxumPath(member_id): AxumPath<i64>,
) -> Result<Response, ApiError> {
    let database = app.database.clone();
    let store = Arc::clone(&app.store);
    let (path, content_type) = blocking(move || {
        let _guard = store.lock().expect("store lock");
        let (path, _scan_id) = member_location(&database, member_id)?;
        let content_type = content_type_for(&path);
        Ok((path, content_type))
    })
    .await?;
    if is_video_file(&path) {
        return stream_file(path, content_type, headers.get(header::RANGE)).await;
    }
    let bytes = blocking(move || read_file(&path)).await?;
    Ok(bytes_response(bytes, content_type))
}

fn trash_checked_members(
    database: &Path,
    group_id: i64,
    member_ids: &[i64],
) -> Result<TrashResponse, ApiError> {
    let conn = open_sql(database)?;
    if !group_exists(&conn, group_id)? {
        return Err(ApiError::not_found(format!("unknown group {group_id}")));
    }

    let mut trashed = Vec::new();
    let mut errors = Vec::new();
    for member_id in member_ids {
        match load_member(&conn, *member_id)? {
            None => errors.push(trash_error(*member_id, "unknown member")),
            Some(member) if member.group_id != group_id => {
                errors.push(trash_error(*member_id, "not in group"));
            }
            Some(member) if !member.checked => {
                errors.push(trash_error(*member_id, "not checked"));
            }
            Some(member) => {
                let outcome = move_to_trash(std::slice::from_ref(&member.path));
                let outcome = &outcome[0];
                if outcome.trashed {
                    conn.execute("DELETE FROM group_member WHERE id = ?1", [member_id])
                        .map_err(|err| ApiError::internal(err.to_string()))?;
                    let _ = fs::remove_file(thumbnail_file(database, member.scan_id, *member_id));
                    trashed.push(*member_id);
                } else {
                    let message = outcome
                        .message
                        .clone()
                        .unwrap_or_else(|| "trash failed".to_string());
                    errors.push(trash_error(*member_id, message));
                }
            }
        }
    }

    let remaining: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM group_member WHERE group_id = ?1",
            [group_id],
            |row| row.get(0),
        )
        .map_err(|err| ApiError::internal(err.to_string()))?;
    if remaining < 2 {
        conn.execute("DELETE FROM group_member WHERE group_id = ?1", [group_id])
            .map_err(|err| ApiError::internal(err.to_string()))?;
        conn.execute("DELETE FROM duplicate_group WHERE id = ?1", [group_id])
            .map_err(|err| ApiError::internal(err.to_string()))?;
    }

    Ok(TrashResponse { trashed, errors })
}

fn trash_error(member_id: i64, message: impl Into<String>) -> TrashErrorBody {
    TrashErrorBody {
        member_id,
        message: message.into(),
    }
}

fn load_member(conn: &Connection, member_id: i64) -> Result<Option<MemberRow>, ApiError> {
    let row = conn
        .query_row(
            "SELECT m.path, m.checked, m.group_id, g.scan_id
             FROM group_member m
             JOIN duplicate_group g ON g.id = m.group_id
             WHERE m.id = ?1",
            [member_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            },
        )
        .optional()
        .map_err(|err| ApiError::internal(err.to_string()))?;
    Ok(row.map(|(path, checked, group_id, scan_id)| MemberRow {
        path: PathBuf::from(path),
        checked: checked != 0,
        group_id,
        scan_id,
    }))
}

fn group_exists(conn: &Connection, group_id: i64) -> Result<bool, ApiError> {
    let found = conn
        .query_row(
            "SELECT 1 FROM duplicate_group WHERE id = ?1",
            [group_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|err| ApiError::internal(err.to_string()))?;
    Ok(found.is_some())
}

fn member_location(database: &Path, member_id: i64) -> Result<(PathBuf, i64), ApiError> {
    let conn = open_sql(database)?;
    let row = conn
        .query_row(
            "SELECT m.path, g.scan_id
             FROM group_member m
             JOIN duplicate_group g ON g.id = m.group_id
             WHERE m.id = ?1",
            [member_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()
        .map_err(|err| ApiError::internal(err.to_string()))?;
    match row {
        Some((path, scan_id)) => Ok((PathBuf::from(path), scan_id)),
        None => Err(ApiError::not_found(format!("unknown member {member_id}"))),
    }
}

fn open_sql(database: &Path) -> Result<Connection, ApiError> {
    let conn = Connection::open(database).map_err(|err| ApiError::internal(err.to_string()))?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(|err| ApiError::internal(err.to_string()))?;
    Ok(conn)
}

fn thumbnail_file(database: &Path, scan_id: i64, member_id: i64) -> PathBuf {
    let parent = match database.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    parent
        .join(scan_id.to_string())
        .join(format!("{member_id}.jpg"))
}

fn read_file(path: &Path) -> Result<Vec<u8>, ApiError> {
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            Err(ApiError::not_found(format!("missing {}", path.display())))
        }
        Err(err) => Err(ApiError::internal(format!("{}: {err}", path.display()))),
    }
}

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("tif" | "tiff") => "image/tiff",
        Some("heic" | "heif") => "image/heic",
        Some("mov") => "video/quicktime",
        Some("mp4" | "m4v") => "video/mp4",
        Some("webm") => "video/webm",
        Some("avi") => "video/x-msvideo",
        _ => "application/octet-stream",
    }
}

fn is_video_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .as_deref(),
        Some("mov" | "mp4" | "m4v" | "avi" | "mkv" | "webm" | "mpg" | "mpeg" | "3gp" | "mts" | "m2ts")
    )
}

fn parse_byte_range(header: &str, len: u64) -> Option<(u64, u64)> {
    let rest = header.trim().strip_prefix("bytes=")?;
    let (start, end) = rest.split_once('-')?;
    if len == 0 {
        return None;
    }
    if start.is_empty() {
        let suffix: u64 = end.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = len.saturating_sub(suffix);
        return Some((start, len - 1));
    }
    let start: u64 = start.parse().ok()?;
    if start >= len {
        return None;
    }
    let end = if end.is_empty() {
        len - 1
    } else {
        end.parse::<u64>().ok()?.min(len - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

async fn stream_file(
    path: PathBuf,
    content_type: &'static str,
    range: Option<&axum::http::HeaderValue>,
) -> Result<Response, ApiError> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    use tokio_util::io::ReaderStream;

    let mut file = tokio::fs::File::open(&path).await.map_err(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            ApiError::not_found(format!("missing {}", path.display()))
        } else {
            ApiError::internal(format!("{}: {err}", path.display()))
        }
    })?;
    let len = file
        .metadata()
        .await
        .map_err(|err| ApiError::internal(err.to_string()))?
        .len();
    let bounds = match range {
        None => None,
        Some(value) => match value.to_str().ok().and_then(|text| parse_byte_range(text, len)) {
            Some(bounds) => Some(bounds),
            None => {
                let mut response = Response::new(Body::empty());
                *response.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
                response.headers_mut().insert(
                    header::CONTENT_RANGE,
                    format!("bytes */{len}").parse().unwrap(),
                );
                return Ok(response);
            }
        },
    };
    if len == 0 {
        let mut response = Response::new(Body::empty());
        let headers = response.headers_mut();
        headers.insert(header::CONTENT_TYPE, content_type.parse().unwrap());
        headers.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
        headers.insert(header::CONTENT_LENGTH, "0".parse().unwrap());
        return Ok(response);
    }
    let (start, end, status) = match bounds {
        Some((start, end)) => (start, end, StatusCode::PARTIAL_CONTENT),
        None => (0, len - 1, StatusCode::OK),
    };
    file.seek(std::io::SeekFrom::Start(start))
        .await
        .map_err(|err| ApiError::internal(err.to_string()))?;
    let length = end - start + 1;
    let body = Body::from_stream(ReaderStream::new(file.take(length)));
    let mut response = Response::new(body);
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, content_type.parse().unwrap());
    headers.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
    headers.insert(
        header::CONTENT_LENGTH,
        length.to_string().parse().unwrap(),
    );
    if status == StatusCode::PARTIAL_CONTENT {
        headers.insert(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{len}").parse().unwrap(),
        );
    }
    Ok(response)
}

fn bytes_response(bytes: Vec<u8>, content_type: &'static str) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, content_type)],
        bytes,
    )
        .into_response()
}

fn progress_json(
    progress: Progress,
    stopped: bool,
    finished: bool,
    scan_id: Option<i64>,
) -> Value {
    let mut body = json!({
        "filesSeen": progress.files_seen,
        "filesHashed": progress.files_hashed,
        "photosCompared": progress.photos_compared,
        "photosMatched": progress.photos_matched,
        "skipped": progress.skipped,
        "stage": progress.stage.as_str(),
        "stageDone": progress.stage_done,
        "stageTotal": progress.stage_total,
        "skipNaming": progress.skip_naming,
        "skipLookalikes": progress.skip_lookalikes,
        "stopped": stopped,
        "finished": finished,
    });
    if let Some(scan_id) = scan_id {
        body["scanId"] = json!(scan_id);
    }
    body
}

fn progress_with_error(progress: Progress, message: String) -> Value {
    let mut body = progress_json(progress, false, true, None);
    body["error"] = json!(message);
    body
}

fn scan_error_message(err: &ScanError) -> String {
    match err {
        ScanError::Walk(WalkError::NotADirectory(path)) => {
            format!("{} is not a directory", path.display())
        }
        ScanError::Walk(WalkError::Io { path, message }) => {
            format!("{}: {message}", path.display())
        }
        ScanError::Store(err) => store_error_message(err),
        ScanError::Io { path, message } => format!("{}: {message}", path.display()),
    }
}

fn folder_json(node: FolderNode) -> Value {
    json!({
        "id": node.id,
        "parentId": node.parent_id,
        "name": node.name,
        "directDuplicateFiles": node.direct_duplicate_files,
        "directFileCount": node.direct_file_count,
        "tag": match node.tag {
            Some(FolderTag::Clear) => Some("clear"),
            Some(FolderTag::Resolved) => Some("resolved"),
            None => None,
        },
    })
}

fn group_json(detail: photo_core::GroupDetail) -> Value {
    json!({
        "groupId": detail.group_id,
        "previewMemberId": detail.preview_member_id,
        "members": detail.members.iter().map(member_json).collect::<Vec<_>>(),
    })
}

fn member_json(member: &MemberView) -> Value {
    json!({
        "id": member.id,
        "relativePath": member.relative_path,
        "size": member.size,
        "percent": member.percent,
        "kind": match member.kind {
            MemberKind::Exact => "exact",
            MemberKind::Similar => "similar",
            MemberKind::Name => "name",
        },
        "checked": member.checked,
        "resolved": member.resolved,
        "bar": member.bar,
        "contentCreated": member.content_created,
        "fileCreated": member.file_created,
        "fileModified": member.file_modified,
    })
}

fn map_rename(err: RenameError) -> ApiError {
    match err {
        RenameError::Rejected(message) => ApiError::bad_request(message),
        RenameError::Missing => ApiError::not_found("unknown member"),
        RenameError::Failed { message, .. } => ApiError::bad_request(message),
    }
}

fn map_store(err: StoreError) -> ApiError {
    match err {
        StoreError::Sqlite(message) if message.contains("unknown") => ApiError::not_found(message),
        StoreError::Sqlite(message) => ApiError::internal(message),
        StoreError::Io { path, message } => {
            ApiError::internal(format!("{}: {message}", path.display()))
        }
    }
}

fn store_error_message(err: &StoreError) -> String {
    match err {
        StoreError::Io { path, message } => format!("{}: {message}", path.display()),
        StoreError::Sqlite(message) => message.clone(),
    }
}

struct Asset {
    status: StatusCode,
    content_type: &'static str,
    body: Vec<u8>,
}

fn web_dist_dir() -> PathBuf {
    let compiled = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/dist");
    if compiled.join("index.html").is_file() {
        return compiled;
    }
    if let Ok(cwd) = std::env::current_dir() {
        for rel in ["web/dist", "../web/dist", "../../web/dist"] {
            let candidate = cwd.join(rel);
            if candidate.join("index.html").is_file() {
                return candidate;
            }
        }
    }
    compiled
}

async fn frontend(uri: Uri) -> Response {
    let asset = asset_for(&web_dist_dir(), uri.path());
    (
        asset.status,
        [(header::CONTENT_TYPE, asset.content_type)],
        asset.body,
    )
        .into_response()
}

fn asset_for(dist: &Path, request_path: &str) -> Asset {
    if !dist.is_dir() {
        return Asset {
            status: StatusCode::NOT_FOUND,
            content_type: "text/plain; charset=utf-8",
            body: b"web/dist is missing. Build the web app so this page can be served.".to_vec(),
        };
    }
    let rel = request_path.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    if rel
        .split(['/', '\\'])
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return plain(StatusCode::NOT_FOUND, "not found");
    }
    let path = dist.join(rel);
    let Ok(dist_root) = dist.canonicalize() else {
        return plain(
            StatusCode::NOT_FOUND,
            "web/dist is missing. Build the web app so this page can be served.",
        );
    };
    let Ok(full) = path.canonicalize() else {
        return plain(StatusCode::NOT_FOUND, "not found");
    };
    if !full.starts_with(&dist_root) {
        return plain(StatusCode::NOT_FOUND, "not found");
    }
    match fs::read(&full) {
        Ok(body) => Asset {
            status: StatusCode::OK,
            content_type: content_type_for_asset(&full),
            body,
        },
        Err(err) => plain(StatusCode::NOT_FOUND, &format!("{}: {err}", full.display())),
    }
}

fn plain(status: StatusCode, message: &str) -> Asset {
    Asset {
        status,
        content_type: "text/plain; charset=utf-8",
        body: message.as_bytes().to_vec(),
    }
}

fn content_type_for_asset(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("json") => "application/json",
        Some("wasm") => "application/wasm",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

async fn blocking<T>(
    work: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError>
where
    T: Send + 'static,
{
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result,
        Err(err) => Err(ApiError::internal(err.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::{asset_for, browser_enabled, DEFAULT_LISTEN_ADDR};
    use axum::http::StatusCode;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn binary_listens_on_loopback_17321() {
        assert_eq!(DEFAULT_LISTEN_ADDR, "127.0.0.1:17321");
    }

    #[test]
    fn photo_tool_open_zero_does_not_open_a_browser() {
        assert!(!browser_enabled(Some("0")));
        assert!(browser_enabled(None));
        assert!(browser_enabled(Some("1")));
    }

    #[test]
    fn dist_index_is_served_and_a_missing_dist_says_so() {
        let missing = std::env::temp_dir().join(format!(
            "photo-tool-dist-missing-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let missing_page = asset_for(&missing, "/");
        let missing_body = String::from_utf8(missing_page.body).unwrap();
        assert_eq!(missing_page.status, StatusCode::NOT_FOUND);
        assert!(
            missing_body.to_ascii_lowercase().contains("dist"),
            "{missing_body}"
        );

        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dist = std::env::temp_dir().join(format!("photo-tool-dist-{id}"));
        fs::create_dir_all(dist.join("assets")).unwrap();
        fs::write(dist.join("index.html"), b"<!doctype html><html></html>").unwrap();
        fs::write(dist.join("assets/app.js"), b"console.log(1)").unwrap();
        let page = asset_for(&dist, "/");
        assert_eq!(page.status, StatusCode::OK);
        assert!(String::from_utf8(page.body).unwrap().contains("<html"));
        let script = asset_for(&dist, "/assets/app.js");
        assert_eq!(script.status, StatusCode::OK);
        assert_eq!(script.body, b"console.log(1)");
        let escaped = asset_for(&dist, "/../secret");
        assert_eq!(escaped.status, StatusCode::NOT_FOUND);
        let _ = fs::remove_dir_all(&dist);
    }
}
