//! The MCP Apps protocol proof (SEP-1865) for torori.
//!
//! A scripted client drives the real binary over stdio through
//! two sessions against the shipped catalogue data with a fresh
//! temp state root per session:
//! - Session A declares `io.modelcontextprotocol/ui` in its
//!   client capabilities: discover must advertise the extension
//!   back, the board must be listable and readable as a `ui://`
//!   resource with the Apps MIME type, and
//!   `torori_catalogue_stats` must carry the
//!   `_meta.ui.resourceUri` link on its tools/list definition.
//! - Session B withholds the extension: the
//!   `torori_catalogue_stats` text result must be byte-identical
//!   to session A's — the App is an enhancement, never the only
//!   path to the data.
//!
//! Plus adversarial reads: an unknown `ui://` URI is a typed
//! refusal, and a URI-less read is refused at the era guard.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use rmcp::ServerHandler;
use serde_json::{Value, json};

use torori::TororiState;
use torori::app;
use torori::server::TororiServer;
use torori::state::Paths;

const TIMEOUT: Duration = Duration::from_secs(60);
static SEQ: AtomicU64 = AtomicU64::new(0);

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data")
}

fn temp_root(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("torori-apps-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn fixture_state(tag: &str) -> (PathBuf, TororiState) {
    let root = temp_root(tag);
    let paths = Paths {
        data_dir: data_dir(),
        state_dir: root.clone(),
    };
    let state = TororiState::load(paths).expect("fixture state loads");
    (root, state)
}

// ---------- scripted client ----------

struct Session {
    stdin: std::process::ChildStdin,
    lines: mpsc::Receiver<String>,
    next_id: i64,
    _child: Child,
    root: PathBuf,
}

fn spawn_server(tag: &str) -> Session {
    spawn_server_profile(tag, None)
}

/// Spawn under an explicit launch profile. The negotiate/fallback test
/// asserts the full tool surface, so its sessions launch with
/// `--profile full` (the launch of record); the binary otherwise
/// resolves the default `core` profile by D-934 precedence.
fn spawn_server_full(tag: &str) -> Session {
    spawn_server_profile(tag, Some("full"))
}

fn spawn_server_profile(tag: &str, profile: Option<&str>) -> Session {
    let root = temp_root(tag);
    let data = data_dir();
    let mut args: Vec<&str> = vec![
        "--data",
        data.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
    ];
    if let Some(profile) = profile {
        args.push("--profile");
        args.push(profile);
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_torori"))
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn torori");
    let stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if tx.send(line.clone()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    Session {
        stdin,
        lines: rx,
        next_id: 0,
        _child: child,
        root,
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn meta(client_capabilities: Value) -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "torori-apps-proof", "version": "0"},
        "io.modelcontextprotocol/clientCapabilities": client_capabilities,
    })
}

impl Session {
    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let frame = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let mut line = serde_json::to_string(&frame).unwrap();
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).unwrap();
        self.stdin.flush().unwrap();
        loop {
            let line = self
                .lines
                .recv_timeout(TIMEOUT)
                .unwrap_or_else(|_| panic!("no response to {method} within {TIMEOUT:?}"));
            let frame: Value = serde_json::from_str(&line).expect("response is JSON");
            if frame.get("id").and_then(Value::as_i64) == Some(id) {
                return frame;
            }
        }
    }

    fn discover(&mut self, client_capabilities: Value) -> Value {
        let frame = self.rpc(
            "server/discover",
            json!({"_meta": meta(client_capabilities)}),
        );
        assert!(frame.get("result").is_some(), "discover failed: {frame}");
        frame["result"].clone()
    }

    /// The backing tool's raw text result (byte-identical
    /// comparison substrate, not parsed JSON).
    fn call_stats_text(&mut self, client_capabilities: &Value) -> String {
        let frame = self.rpc(
            "tools/call",
            json!({
                "name": "torori_catalogue_stats",
                "arguments": {},
                "_meta": meta(client_capabilities.clone()),
            }),
        );
        let result = frame
            .get("result")
            .unwrap_or_else(|| panic!("no result: {frame}"));
        assert_ne!(
            result.get("isError").and_then(Value::as_bool),
            Some(true),
            "torori_catalogue_stats errored: {frame}"
        );
        result["content"][0]["text"]
            .as_str()
            .expect("text content")
            .to_string()
    }
}

// ---------- validation half ----------

#[test]
fn capabilities_advertise_the_apps_extension() {
    let (root, state) = fixture_state("caps");
    let server = TororiServer::new(state, torori::profile::ToolProfile::full());
    let info = server.get_info();
    let caps = &info.capabilities;
    assert!(caps.tools.is_some(), "tools capability kept");
    assert!(caps.resources.is_some(), "resources capability added");
    let extensions = caps.extensions.as_ref().expect("extensions advertised");
    let ui = extensions
        .get(app::UI_EXTENSION_ID)
        .expect("Apps extension advertised");
    assert_eq!(ui["mimeTypes"], json!([app::APP_MIME_TYPE]));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn board_renders_the_live_catalogue() {
    let (root, state) = fixture_state("render");
    let html = app::render_board(&state);
    assert!(html.contains("Sound catalogue"), "page title present");
    assert!(html.contains("id=\"board-data\""), "payload block present");
    let entries = state.status()["counts"]["catalogue_entries"].clone();
    assert!(
        html.contains(&format!("\"catalogue_entries\":{entries}")),
        "board payload carries the live catalogue count"
    );
    assert!(
        !html.contains("src=\"http"),
        "no external resources: the CSP promise is kept by construction"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn apps_session_negotiates_fetches_and_falls_back() {
    let ui_caps = json!({
        "io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}
    });

    // Session A — the client declares the Apps extension.
    let mut a = spawn_server_full("a");
    let discovered = a.discover(ui_caps.clone());
    let extensions = &discovered["capabilities"]["extensions"];
    assert_eq!(
        extensions["io.modelcontextprotocol/ui"]["mimeTypes"],
        json!([app::APP_MIME_TYPE]),
        "discover advertises the Apps extension: {discovered}"
    );
    assert!(
        discovered["capabilities"]["resources"].is_object(),
        "resources capability advertised"
    );
    assert!(
        discovered["capabilities"]["tools"].is_object(),
        "tools capability kept"
    );

    let frame = a.rpc("resources/list", json!({"_meta": meta(ui_caps.clone())}));
    let resources = frame["result"]["resources"]
        .as_array()
        .expect("resources array");
    assert_eq!(resources.len(), 1, "exactly the board resource");
    let resource = &resources[0];
    assert_eq!(resource["uri"], app::BOARD_URI);
    assert_eq!(resource["mimeType"], app::APP_MIME_TYPE);
    for key in [
        "connectDomains",
        "resourceDomains",
        "frameDomains",
        "baseUriDomains",
    ] {
        assert_eq!(
            resource["_meta"]["ui"]["csp"][key],
            json!([]),
            "resource _meta.ui.csp.{key} must be empty"
        );
    }
    assert_eq!(resource["_meta"]["ui"]["permissions"], json!({}));

    let frame = a.rpc(
        "resources/read",
        json!({"uri": app::BOARD_URI, "_meta": meta(ui_caps.clone())}),
    );
    let contents = frame["result"]["contents"]
        .as_array()
        .expect("contents array");
    assert_eq!(contents.len(), 1);
    assert_eq!(contents[0]["mimeType"], app::APP_MIME_TYPE);
    assert_eq!(
        contents[0]["_meta"]["ui"]["csp"]["connectDomains"],
        json!([]),
        "content item carries the same CSP _meta"
    );
    let html = contents[0]["text"].as_str().expect("html text");
    assert!(html.contains("id=\"board-data\""), "payload block present");
    assert!(
        html.contains("\"catalogue_entries\":"),
        "board is rendered from live data"
    );

    let frame = a.rpc("tools/list", json!({"_meta": meta(ui_caps.clone())}));
    let tools = frame["result"]["tools"].as_array().expect("tools array");

    assert_eq!(tools.len(), 25, "the full surface is unchanged");

    let stats_tool = tools
        .iter()
        .find(|t| t["name"] == "torori_catalogue_stats")
        .expect("torori_catalogue_stats served");
    assert_eq!(
        stats_tool["_meta"]["ui"]["resourceUri"],
        app::BOARD_URI,
        "the backing tool's definition links its App resource"
    );

    let stats_a = a.call_stats_text(&ui_caps);
    let parsed: Value = serde_json::from_str(&stats_a).expect("stats text is JSON");
    assert!(parsed["total"].is_number(), "stats payload is complete");
    drop(a);

    // Session B — the client withholds the extension entirely.
    let mut b = spawn_server_full("b");
    b.discover(json!({}));
    let stats_b = b.call_stats_text(&json!({}));
    assert_eq!(
        stats_a, stats_b,
        "backing tool text must be byte-identical with/without the extension"
    );
}

#[test]
fn unknown_resource_read_is_a_typed_refusal() {
    let ui_caps = json!({
        "io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}
    });
    let mut s = spawn_server("unknown");
    s.discover(ui_caps.clone());
    let frame = s.rpc(
        "resources/read",
        json!({"uri": "ui://torori/nope", "_meta": meta(ui_caps)}),
    );
    assert_eq!(frame["error"]["code"], -32602, "typed refusal: {frame}");
    assert!(
        frame["error"]["message"]
            .as_str()
            .unwrap()
            .contains("ui://torori/nope"),
        "refusal names the URI: {frame}"
    );
}

#[test]
fn read_without_uri_is_refused_at_the_guard() {
    let mut s = spawn_server("nouri");
    let frame = s.rpc("resources/read", json!({"_meta": meta(json!({}))}));
    assert_eq!(frame["error"]["code"], -32602, "guard refusal: {frame}");
    assert_eq!(
        frame["error"]["message"], "resources/read requires a uri",
        "guard refusal message: {frame}"
    );
}
