use image::RgbImage;
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct TestServer {
    child: Child,
    addr: SocketAddr,
    root: PathBuf,
    dir: PathBuf,
}

impl TestServer {
    fn start() -> Self {
        let dir = unique_dir("server");
        let root = dir.join("root");
        fs::create_dir_all(root.join("copies")).unwrap();
        fs::create_dir_all(root.join("empty")).unwrap();
        let photo = root.join("copies/a.jpg");
        RgbImage::from_fn(64, 64, |x, y| {
            image::Rgb([(x * 3) as u8, (y * 5) as u8, 30])
        })
        .save(&photo)
        .unwrap();
        fs::copy(&photo, root.join("copies/b.jpg")).unwrap();

        let db = dir.join("db").join("photo-tool.sqlite");
        let mut child = Command::new(env!("CARGO_BIN_EXE_server"))
            .env("PHOTO_TOOL_OPEN", "0")
            .env("PHOTO_TOOL_BIND", "127.0.0.1:0")
            .env("PHOTO_TOOL_DB", &db)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut line = String::new();
            let mut reader = BufReader::new(stdout);
            let _ = reader.read_line(&mut line);
            let _ = tx.send(line);
        });
        let line = rx
            .recv_timeout(Duration::from_secs(15))
            .expect("server did not report its listen address");
        let addr: SocketAddr = line
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("server listen line was {line:?}"));
        Self {
            child,
            addr,
            root,
            dir,
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn unique_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("photo-tool-{label}-{nanos}-{id}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn client() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(60))
        .build()
}

fn exchange(addr: SocketAddr, method: &str, path: &str, body: Option<&str>) -> (u16, Vec<u8>) {
    let url = format!("http://{addr}{path}");
    let request = client().request(method, &url);
    let result = if let Some(body) = body {
        request
            .set("Content-Type", "application/json")
            .send_string(body)
    } else {
        request.call()
    };
    match result {
        Ok(response) => {
            let status = response.status();
            let mut bytes = Vec::new();
            response.into_reader().read_to_end(&mut bytes).unwrap();
            (status, bytes)
        }
        Err(ureq::Error::Status(status, response)) => {
            let mut bytes = Vec::new();
            let _ = response.into_reader().read_to_end(&mut bytes);
            (status, bytes)
        }
        Err(err) => panic!("{method} {path} failed: {err}"),
    }
}

fn get_json(addr: SocketAddr, path: &str) -> Value {
    let (status, bytes) = exchange(addr, "GET", path, None);
    assert!(
        (200..300).contains(&status),
        "GET {path} -> {status} {}",
        String::from_utf8_lossy(&bytes)
    );
    serde_json::from_slice(&bytes).unwrap_or_else(|err| {
        panic!(
            "GET {path} was not json ({err}): {}",
            String::from_utf8_lossy(&bytes)
        )
    })
}

fn post_ok(addr: SocketAddr, path: &str, body: Value) {
    let (status, bytes) = exchange(addr, "POST", path, Some(&body.to_string()));
    assert!(
        (200..300).contains(&status),
        "POST {path} -> {status} {}",
        String::from_utf8_lossy(&bytes)
    );
}

fn post_json(addr: SocketAddr, path: &str, body: &Value) -> Value {
    let (status, bytes) = exchange(addr, "POST", path, Some(&body.to_string()));
    assert!(
        (200..300).contains(&status),
        "POST {path} -> {status} {}",
        String::from_utf8_lossy(&bytes)
    );
    serde_json::from_slice(&bytes).unwrap_or_else(|err| {
        panic!(
            "POST {path} was not json ({err}): {}",
            String::from_utf8_lossy(&bytes)
        )
    })
}

fn folder_named<'a>(folders: &'a Value, name: &str) -> &'a Value {
    folders
        .as_array()
        .unwrap()
        .iter()
        .find(|folder| folder["name"] == name)
        .unwrap_or_else(|| panic!("folder {name} missing from {folders}"))
}

fn post_scan_body(addr: SocketAddr, body: Value) -> (u16, Vec<u8>) {
    exchange(addr, "POST", "/api/scans", Some(&body.to_string()))
}

fn post_scan(addr: SocketAddr, root: &str) -> i64 {
    let (status, bytes) = post_scan_body(addr, json!({ "root": root }));
    assert!(
        (200..300).contains(&status),
        "POST /api/scans -> {status} {}",
        String::from_utf8_lossy(&bytes)
    );
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    body["runId"].as_i64().unwrap()
}

fn wait_for_finished_run(addr: SocketAddr, run_id: i64) -> Value {
    let start = Instant::now();
    loop {
        if start.elapsed() > Duration::from_secs(60) {
            panic!("timed out waiting for run {run_id}");
        }
        let progress = get_json(addr, &format!("/api/runs/{run_id}"));
        if progress["finished"] == json!(true) {
            return progress;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn scan_id_from_progress(progress: &Value) -> i64 {
    progress["scanId"]
        .as_i64()
        .unwrap_or_else(|| panic!("expected scanId in {progress}"))
}

fn wait_for_copies(addr: SocketAddr, run_id: i64) -> (i64, Value) {
    let start = Instant::now();
    loop {
        if start.elapsed() > Duration::from_secs(60) {
            panic!("timed out waiting for the duplicate group");
        }
        let progress = get_json(addr, &format!("/api/runs/{run_id}"));
        if progress["finished"] != json!(true) {
            thread::sleep(Duration::from_millis(50));
            continue;
        }
        let scan_id = scan_id_from_progress(&progress);
        let folders = get_json(addr, &format!("/api/scans/{scan_id}/folders"));
        if folders
            .as_array()
            .unwrap()
            .iter()
            .any(|folder| folder["name"] == "copies")
        {
            let copies = folder_named(&folders, "copies");
            let folder_id = copies["id"].as_i64().unwrap();
            let groups = get_json(addr, &format!("/api/folders/{folder_id}/groups"));
            if !groups.as_array().unwrap().is_empty() {
                return (folder_id, groups);
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn member_id(detail: &Value, file_name: &str) -> i64 {
    detail["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|member| member["relativePath"] == format!("copies/{file_name}"))
        .unwrap_or_else(|| panic!("member {file_name} missing from {detail}"))["id"]
        .as_i64()
        .unwrap()
}

#[test]
fn server_binds_loopback_and_trashes_only_checked_members() {
    let server = TestServer::start();
    let addr = server.addr;
    assert_eq!(addr.ip().to_string(), "127.0.0.1");

    let (root_status, root_bytes) = exchange(addr, "GET", "/", None);
    let root_body = String::from_utf8_lossy(&root_bytes);
    let root_lower = root_body.to_ascii_lowercase();
    assert!(
        !root_body.trim().is_empty(),
        "GET / returned an empty body (status {root_status})"
    );
    assert!(
        root_lower.contains("<html") || root_lower.contains("dist"),
        "GET / -> {root_status} {root_body}"
    );

    let root = server.root.to_str().unwrap();
    let run_id = post_scan(addr, root);
    let (copies_id, groups) = wait_for_copies(addr, run_id);
    let scan_id = {
        let progress = wait_for_finished_run(addr, run_id);
        scan_id_from_progress(&progress)
    };

    let folders = get_json(addr, &format!("/api/scans/{scan_id}/folders"));
    let empty = folder_named(&folders, "empty");
    let copies = folder_named(&folders, "copies");
    assert_eq!(empty["tag"], json!("clear"));
    assert!(copies["tag"].is_null());
    assert_eq!(copies["directDuplicateFiles"], json!(1));
    assert_eq!(copies["directFileCount"], json!(2));
    assert_eq!(empty["directFileCount"], json!(0));
    assert!(copies.get("parentId").is_some());

    let empty_id = empty["id"].as_i64().unwrap();
    post_ok(
        addr,
        &format!("/api/folders/{empty_id}/resolved"),
        json!({ "resolved": true }),
    );
    let folders = get_json(addr, &format!("/api/scans/{scan_id}/folders"));
    assert_eq!(folder_named(&folders, "empty")["tag"], json!("resolved"));

    let progress = get_json(addr, &format!("/api/runs/{run_id}"));
    assert!(progress["filesSeen"].as_u64().unwrap() >= 2);
    assert!(progress.get("filesHashed").is_some());
    assert!(progress.get("photosCompared").is_some());
    assert!(progress.get("photosMatched").is_some());
    assert!(progress.get("skipped").is_some());
    assert_eq!(progress["stopped"], json!(false));

    let canonical = fs::canonicalize(&server.root).unwrap();
    let settings = get_json(addr, "/api/settings");
    assert_eq!(
        settings["lastRoot"].as_str().unwrap(),
        canonical.to_str().unwrap()
    );

    assert_eq!(groups[0]["filesFromFolder"], json!(2));
    assert_eq!(groups[0]["copyCount"], json!(2));
    assert!(groups[0]["thumbMemberId"].is_number());
    let group_id = groups[0]["groupId"].as_i64().unwrap();
    let detail = get_json(addr, &format!("/api/groups/{group_id}"));
    assert!(detail["previewMemberId"].is_number());
    let member_a = member_id(&detail, "a.jpg");
    let member_b = member_id(&detail, "b.jpg");
    assert_eq!(
        detail["members"]
            .as_array()
            .unwrap()
            .iter()
            .find(|member| member["id"] == member_a)
            .unwrap()["kind"],
        json!("exact")
    );

    let (preview_status, preview) = exchange(
        addr,
        "GET",
        &format!("/api/members/{member_a}/preview"),
        None,
    );
    assert_eq!(preview_status, 200);
    assert_eq!(preview, fs::read(server.root.join("copies/a.jpg")).unwrap());
    let (thumb_status, thumb) =
        exchange(addr, "GET", &format!("/api/members/{member_a}/thumb"), None);
    assert_eq!(thumb_status, 200);
    assert_eq!(thumb, fs::read(server.root.join("copies/a.jpg")).unwrap());

    post_ok(
        addr,
        &format!("/api/members/{member_a}/checked"),
        json!({ "checked": true }),
    );
    let (status, bytes) = exchange(
        addr,
        "POST",
        &format!("/api/groups/{group_id}/trash"),
        Some(&json!({ "memberIds": [member_a, member_b] }).to_string()),
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["trashed"], json!([member_a]));
    assert_eq!(
        body["errors"],
        json!([{ "memberId": member_b, "message": "not checked" }])
    );

    let path_a = server.root.join("copies/a.jpg");
    let path_b = server.root.join("copies/b.jpg");
    assert!(!path_a.exists());
    assert!(path_b.exists());

    let (missing, _) = exchange(addr, "GET", &format!("/api/groups/{group_id}"), None);
    assert_eq!(missing, 404);
    let remaining = get_json(addr, &format!("/api/folders/{copies_id}/groups"));
    assert!(remaining.as_array().unwrap().is_empty());

    let (stop_status, _) = exchange(
        addr,
        "POST",
        &format!("/api/runs/{run_id}/stop"),
        Some("{}"),
    );
    assert!((200..300).contains(&stop_status));
}

#[test]
fn folder_files() {
    let server = TestServer::start();
    let addr = server.addr;
    let root = server.root.to_str().unwrap();
    let run_id = post_scan(addr, root);
    let (folder_id, _groups) = wait_for_copies(addr, run_id);

    let only = server.root.join("copies/only.jpg");
    RgbImage::from_fn(8, 8, |x, y| image::Rgb([(x * 11) as u8, (y * 7) as u8, 40]))
        .save(&only)
        .unwrap();

    let files = get_json(addr, &format!("/api/folders/{folder_id}/files"));
    let loose = files
        .as_array()
        .unwrap()
        .iter()
        .find(|file| file["name"] == "only.jpg")
        .unwrap();
    assert_eq!(loose["memberId"], json!(null));
    assert_eq!(loose["groupId"], json!(null));
    assert!(
        files
            .as_array()
            .unwrap()
            .iter()
            .any(|file| file["groupId"].is_i64())
    );
    assert!(files
        .as_array()
        .unwrap()
        .iter()
        .all(|file| !file["relativePath"].as_str().unwrap().contains("backup")));
}

#[test]
fn folder_file_media() {
    let server = TestServer::start();
    let addr = server.addr;
    let root = server.root.to_str().unwrap();
    let run_id = post_scan(addr, root);
    let (folder_id, _groups) = wait_for_copies(addr, run_id);

    let only = server.root.join("copies/only.jpg");
    RgbImage::from_fn(8, 8, |x, y| image::Rgb([(x * 11) as u8, (y * 7) as u8, 40]))
        .save(&only)
        .unwrap();

    let (thumb_status, thumb) = exchange(
        addr,
        "GET",
        &format!(
            "/api/folders/{folder_id}/file/thumb?path={}",
            "copies%2Fonly.jpg"
        ),
        None,
    );
    assert_eq!(thumb_status, 200);
    assert_eq!(thumb, fs::read(&only).unwrap());

    let (outside_status, _) = exchange(
        addr,
        "GET",
        &format!(
            "/api/folders/{folder_id}/file/preview?path={}",
            "..%2Fsecret.jpg"
        ),
        None,
    );
    assert_eq!(outside_status, 404);
}

#[test]
fn trash_loose_folder_file() {
    let server = TestServer::start();
    let addr = server.addr;
    let root = server.root.to_str().unwrap();
    let run_id = post_scan(addr, root);
    let (folder_id, _groups) = wait_for_copies(addr, run_id);

    let loose_path = server.root.join("copies/only.jpg");
    RgbImage::from_fn(8, 8, |x, y| image::Rgb([(x * 11) as u8, (y * 7) as u8, 40]))
        .save(&loose_path)
        .unwrap();
    let outside = server.dir.join("secret.jpg");
    fs::write(&outside, b"keep").unwrap();

    let relative = "copies/only.jpg";
    let trashed = post_json(
        addr,
        &format!("/api/folders/{folder_id}/trash"),
        &json!({ "paths": [relative] }),
    );
    assert_eq!(trashed["trashed"], json!([relative]));
    assert!(!loose_path.exists());

    let denied = post_json(
        addr,
        &format!("/api/folders/{folder_id}/trash"),
        &json!({ "paths": ["../secret.jpg"] }),
    );
    assert_eq!(denied["errors"][0]["path"], "../secret.jpg");
    assert!(!loose_path.exists());
    assert!(outside.exists());
}

#[test]
fn scans_list_empty_then_one_after_successful_finish() {
    let server = TestServer::start();
    let addr = server.addr;
    let root = server.root.to_str().unwrap();

    let empty = get_json(addr, "/api/scans");
    assert_eq!(empty["scans"], json!([]));

    let run_id = post_scan(addr, root);
    let progress = wait_for_finished_run(addr, run_id);
    let scan_id = scan_id_from_progress(&progress);

    let list = get_json(addr, "/api/scans");
    let scans = list["scans"].as_array().unwrap();
    assert_eq!(scans.len(), 1);
    assert_eq!(scans[0]["id"], json!(scan_id));

    let folders = get_json(addr, &format!("/api/scans/{scan_id}/folders"));
    assert!(folder_named(&folders, "copies").is_object());
}

#[test]
fn fourth_successful_scan_evicts_oldest_from_list() {
    let server = TestServer::start();
    let addr = server.addr;
    let root = server.root.to_str().unwrap();

    let mut finished_scan_ids = Vec::new();
    for _ in 0..4 {
        let run_id = post_scan(addr, root);
        let progress = wait_for_finished_run(addr, run_id);
        finished_scan_ids.push(scan_id_from_progress(&progress));
    }

    let list = get_json(addr, "/api/scans");
    let ids: Vec<i64> = list["scans"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids.len(), 3);
    assert_eq!(ids, vec![finished_scan_ids[3], finished_scan_ids[2], finished_scan_ids[1]]);
}

#[test]
fn stopped_scan_does_not_appear_in_list() {
    let server = TestServer::start();
    let addr = server.addr;
    let root = server.root.to_str().unwrap();

    let run_id = post_scan(addr, root);
    post_ok(addr, &format!("/api/runs/{run_id}/stop"), json!({}));
    let progress = wait_for_finished_run(addr, run_id);
    assert_eq!(progress["stopped"], json!(true));
    assert!(progress.get("scanId").is_some());

    let list = get_json(addr, "/api/scans");
    assert_eq!(list["scans"], json!([]));
}

#[test]
fn failed_rescan_returns_an_error_instead_of_the_previous_review() {
    let server = TestServer::start();
    let addr = server.addr;
    let root = server.root.to_str().unwrap();
    let run_id = post_scan(addr, root);
    let _ = wait_for_copies(addr, run_id);
    let first_scan_id = scan_id_from_progress(&get_json(addr, &format!("/api/runs/{run_id}")));

    fs::remove_dir_all(&server.root).unwrap();
    fs::write(&server.root, b"not-a-directory").unwrap();
    let failed_run = post_scan(addr, root);

    let start = Instant::now();
    let mut last = Value::Null;
    loop {
        if start.elapsed() > Duration::from_secs(15) {
            panic!("scan did not report an error: {last}");
        }
        let (status, bytes) = exchange(addr, "GET", &format!("/api/runs/{failed_run}"), None);
        assert!(
            (200..300).contains(&status),
            "GET scan -> {status} {}",
            String::from_utf8_lossy(&bytes)
        );
        last = serde_json::from_slice(&bytes).unwrap();
        if last
            .get("error")
            .and_then(|value| value.as_str())
            .is_some_and(|message| !message.is_empty())
        {
            assert!(last.get("scanId").is_none());
            break;
        }
        thread::sleep(Duration::from_millis(30));
    }

    let list = get_json(addr, "/api/scans");
    let scans = list["scans"].as_array().unwrap();
    assert_eq!(scans.len(), 1);
    assert_eq!(scans[0]["id"], json!(first_scan_id));
}

#[test]
fn create_scan_rejects_waive_below_join() {
    let server = TestServer::start();
    let addr = server.addr;
    let root = server.root.to_str().unwrap();
    let (status, bytes) = post_scan_body(
        addr,
        json!({
            "root": root,
            "structureJoin": 75,
            "structureColorWaive": 70,
        }),
    );
    assert_eq!(status, 400, "{}", String::from_utf8_lossy(&bytes));
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(body["message"].as_str().unwrap().contains("Structure color-waive"));
}

#[test]
fn create_scan_rejects_out_of_range_threshold_with_readable_message() {
    let server = TestServer::start();
    let addr = server.addr;
    let root = server.root.to_str().unwrap();
    let (status, bytes) = post_scan_body(
        addr,
        json!({
            "root": root,
            "structureJoin": 256,
        }),
    );
    assert_eq!(status, 400, "{}", String::from_utf8_lossy(&bytes));
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(body["message"]
        .as_str()
        .unwrap()
        .contains("Structure join"));
}

#[test]
fn create_scan_ignores_invalid_thresholds_when_lookalikes_off() {
    let server = TestServer::start();
    let addr = server.addr;
    let root = server.root.to_str().unwrap();
    let (status, bytes) = post_scan_body(
        addr,
        json!({
            "root": root,
            "matchLookalikes": false,
            "structureJoin": 256,
            "structureColorWaive": 70,
        }),
    );
    assert!(
        (200..300).contains(&status),
        "POST /api/scans -> {status} {}",
        String::from_utf8_lossy(&bytes)
    );
}

#[test]
fn create_scan_with_lookalikes_off_progress_reports_skip_lookalikes() {
    let server = TestServer::start();
    let addr = server.addr;
    let root = server.root.to_str().unwrap();
    let (status, bytes) = post_scan_body(
        addr,
        json!({ "root": root, "matchLookalikes": false }),
    );
    assert!(
        (200..300).contains(&status),
        "POST /api/scans -> {status} {}",
        String::from_utf8_lossy(&bytes)
    );
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    let run_id = body["runId"].as_i64().unwrap();

    let start = Instant::now();
    let mut saw_skip_lookalikes = false;
    loop {
        if start.elapsed() > Duration::from_secs(60) {
            panic!("timed out waiting for run {run_id}");
        }
        let progress = get_json(addr, &format!("/api/runs/{run_id}"));
        if progress["skipLookalikes"] == json!(true) {
            saw_skip_lookalikes = true;
        }
        if progress["finished"] == json!(true) {
            assert!(
                saw_skip_lookalikes,
                "expected skipLookalikes true in progress snapshots: last={progress}"
            );
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn scans_list_includes_match_options_from_completed_run() {
    let server = TestServer::start();
    let addr = server.addr;
    let root = server.root.to_str().unwrap();
    let (status, bytes) = post_scan_body(
        addr,
        json!({ "root": root, "matchNames": false }),
    );
    assert!(
        (200..300).contains(&status),
        "POST /api/scans -> {status} {}",
        String::from_utf8_lossy(&bytes)
    );
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    let run_id = body["runId"].as_i64().unwrap();
    wait_for_finished_run(addr, run_id);

    let list = get_json(addr, "/api/scans");
    let scans = list["scans"].as_array().unwrap();
    assert_eq!(scans.len(), 1);
    assert_eq!(scans[0]["matchNames"], json!(false));
    assert_eq!(scans[0]["matchLookalikes"], json!(true));
}
