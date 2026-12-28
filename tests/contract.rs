//! Wire-level contract tests: spawn the real binary, speak
//! NDJSON, correlate by JSON-RPC id (rmcp dispatches pipelined
//! requests concurrently and answers out of order legally —
//! WS2 W1 §3.3).

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct Session {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    root: std::path::PathBuf,
}

fn meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "torori-contract", "version": "0"},
        "io.modelcontextprotocol/clientCapabilities": {}
    })
}

fn spawn() -> Session {
    spawn_with(&[], &[])
}

fn spawn_with(extra_args: &[&str], envs: &[(&str, &str)]) -> Session {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("torori-contract-{}-{n}", std::process::id()));
    let data = format!("{}/data", env!("CARGO_MANIFEST_DIR"));
    let mut command = Command::new(env!("CARGO_BIN_EXE_torori"));
    command
        .args(["--data", &data, "--root", root.to_str().unwrap()])
        .args(extra_args)
        // Isolate the launch from the test machine's own profile
        // selectors and config files (D-934 precedence inputs).
        .env_remove("TORORI_TOOL_PROFILE")
        .env_remove("TORORI_CONFIG")
        .env("XDG_CONFIG_HOME", root.join("xdg-config"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (key, value) in envs {
        command.env(key, value);
    }
    let mut child = command.spawn().expect("spawn torori");
    let stdin = child.stdin.take().unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    Session {
        child,
        stdin,
        stdout,
        root,
    }
}

impl Session {
    fn send(&mut self, frame: &Value) {
        let line = serde_json::to_string(frame).unwrap();
        writeln!(self.stdin, "{line}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn send_raw(&mut self, line: &str) {
        writeln!(self.stdin, "{line}").unwrap();
        self.stdin.flush().unwrap();
    }

    /// Read one response frame (every harness frame sent here
    /// produces exactly one response; notifications produce none
    /// and are never sent mid-sequence by these tests).
    fn read(&mut self) -> Value {
        let mut buf = String::new();
        self.stdout.read_line(&mut buf).unwrap();
        serde_json::from_str(buf.trim()).unwrap_or_else(|_| panic!("non-JSON output: {buf}"))
    }

    fn request(&mut self, id: u64, method: &str, params: Value) -> Value {
        let mut params = params;
        params
            .as_object_mut()
            .unwrap()
            .insert("_meta".into(), meta());
        self.send(&json!({"id": id, "jsonrpc": "2.0", "method": method, "params": params}));
        self.read()
    }

    fn call(&mut self, id: u64, name: &str, args: Value) -> Value {
        self.request(id, "tools/call", json!({"name": name, "arguments": args}))
    }

    /// Extract a tool result's text payload as JSON.
    fn payload(resp: &Value) -> Value {
        let text = resp["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("no text content in {resp}"));
        serde_json::from_str(text).unwrap_or_else(|_| panic!("payload not JSON: {text}"))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn discover_advertises_only_the_modern_version() {
    let mut s = spawn();
    let resp = s.request(1, "server/discover", json!({}));
    let supported = &resp["result"]["supportedVersions"];
    assert_eq!(supported, &json!(["2026-07-28"]), "discover: {resp}");
}

#[test]
fn legacy_initialize_is_refused_and_the_server_stays_up() {
    let mut s = spawn();
    s.send(&json!({"id": 1, "jsonrpc": "2.0", "method": "initialize",
        "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                   "clientInfo": {"name": "legacy", "version": "0"}}}));
    let resp = s.read();
    assert_eq!(resp["error"]["code"], -32022, "refusal: {resp}");
    assert_eq!(resp["error"]["data"]["supported"], json!(["2026-07-28"]));
    // The same session still serves modern frames afterwards.
    let list = s.request(2, "tools/list", json!({}));
    assert!(list["result"]["tools"].is_array(), "list: {list}");
}

#[test]
fn every_tool_is_annotated_with_a_properties_schema() {
    // The full surface (D-934): the default launch now serves

    // the core profile only, so the 25-tool annotation sweep

    // launches the explicit full profile.
    let mut s = spawn_with(&["--profile", "full"], &[]);
    let list = s.request(1, "tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    // All stages: 1 + 4 + 4 + 5 + 4 + 2 + 1 + 4 (vc) = 25 tools.
    assert_eq!(tools.len(), 25, "tools: {tools:?}");

    for tool in tools {
        assert_eq!(tool["outputSchema"]["type"], "object", "tool: {tool}");
        assert_eq!(tool["inputSchema"]["type"], "object", "tool: {tool}");
        assert!(
            tool["inputSchema"]["properties"].is_object(),
            "properties present on 100% of schemas: {tool}"
        );
        for hint in ["readOnlyHint", "destructiveHint", "idempotentHint"] {
            assert!(
                tool["annotations"][hint].is_boolean(),
                "annotation {hint} present: {tool}"
            );
        }
    }
    let status = tools.iter().find(|t| t["name"] == "torori_status").unwrap();
    assert_eq!(status["annotations"]["readOnlyHint"], true);
    let transition = tools
        .iter()
        .find(|t| t["name"] == "torori_catalogue_transition")
        .unwrap();
    assert_eq!(transition["annotations"]["readOnlyHint"], false);
    assert_eq!(transition["annotations"]["destructiveHint"], false);
    let enhance = tools
        .iter()
        .find(|t| t["name"] == "torori_enhance")
        .unwrap();
    assert_eq!(enhance["annotations"]["readOnlyHint"], false);
    assert_eq!(enhance["annotations"]["destructiveHint"], false);
    assert_eq!(enhance["annotations"]["idempotentHint"], false);
}

#[test]
fn status_call_returns_server_counts() {
    let mut s = spawn();
    let resp = s.call(1, "torori_status", json!({}));
    assert_ne!(resp["result"]["isError"], true, "status call: {resp}");
    let payload = Session::payload(&resp);
    assert_eq!(payload["name"], "torori");
    assert_eq!(payload["protocol"], "2026-07-28");
    assert_eq!(payload["tool_profile"], "core");
    assert!(payload["counts"]["catalogue_entries"].is_number());
}

#[test]
fn unknown_tool_is_a_protocol_error() {
    let mut s = spawn();
    let resp = s.call(1, "torori_nope", json!({}));
    assert_eq!(resp["error"]["code"], -32602, "unknown tool: {resp}");
    assert!(
        resp["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unknown tool")
    );
}

#[test]
fn empty_list_methods_answer_empty_lists_not_method_not_found() {
    let mut s = spawn();
    let resp = s.request(1, "prompts/list", json!({}));
    assert_eq!(resp["result"]["prompts"], json!([]), "prompts/list: {resp}");
    let resp = s.request(2, "resources/templates/list", json!({}));
    assert_eq!(
        resp["result"]["resourceTemplates"],
        json!([]),
        "resources/templates/list: {resp}"
    );
}

#[test]
fn discover_carries_the_server_instructions() {
    let mut s = spawn();
    let resp = s.request(1, "server/discover", json!({}));
    let instructions = resp["result"]["instructions"]
        .as_str()
        .unwrap_or_else(|| panic!("no instructions in discover: {resp}"));
    assert_eq!(instructions.chars().count(), 1870, "instructions: {resp}");
    assert!(
        instructions.starts_with("Start with torori_status"),
        "instructions: {resp}"
    );
}

#[test]
fn status_call_returns_structured_content_matching_the_text_payload() {
    let mut s = spawn();
    let resp = s.call(1, "torori_status", json!({}));
    let structured = &resp["result"]["structuredContent"];
    assert!(structured.is_object(), "structuredContent: {resp}");
    assert_eq!(structured, &Session::payload(&resp), "call: {resp}");
}

#[test]
fn unknown_method_and_malformed_lines_get_protocol_errors() {
    let mut s = spawn();
    let resp = s.request(1, "bogus/method", json!({}));
    assert_eq!(resp["error"]["code"], -32601, "unknown method: {resp}");
    s.send_raw("this is not json");
    let resp = s.read();
    assert_eq!(resp["error"]["code"], -32700, "parse error: {resp}");
    assert_eq!(resp["id"], Value::Null);
    s.send_raw("[1,2,3]");
    let resp = s.read();
    assert_eq!(resp["error"]["code"], -32600, "non-object: {resp}");
}

#[test]
fn notification_is_dropped_unexecuted_and_session_continues() {
    let mut s = spawn();
    // Notification-shaped tools/call: dropped, never executed.
    s.send(&json!({"jsonrpc": "2.0", "method": "tools/call",
        "params": {"name": "torori_status", "arguments": {}}}));
    // Give the server a beat; the next response must be the
    // response to id 1, not the notification's.
    std::thread::sleep(Duration::from_millis(200));
    let resp = s.request(1, "tools/list", json!({}));
    assert_eq!(resp["id"], 1);
    assert!(resp["result"]["tools"].is_array());
}

/// F11 regression gate (2026-12-01): a client that sends a slow
/// WRITE-class call and immediately closes stdin (EOF after send —
/// the estate's own probe pattern) must still receive that call's
/// response. Confirmed mechanism: the guard shut the SDK duplex
/// down the moment stdin hit EOF; rmcp's serve loop treats that
/// transport EOF as `QuitReason::Closed` and drains in-flight
/// responses under a 5 s timeout (rmcp 3.8 `service.rs`), so a
/// handler still running after 5 s has its response dropped and
/// its async future cancelled — while torori's handler work runs
/// on `spawn_blocking`, detached from that cancellation, so it
/// completes silently on disk: `torori_comp_assemble` wrote
/// comp.wav + manifest.ron and the caller never heard back (3/3
/// in validation lane V3; a 1 s comp measured 15-17 s end-to-end
/// in a contended debug build). Fast calls and error paths finish
/// inside the drain window, which is why only the slow happy path
/// lost its response — and why this fixture uses a 4 s comp: it
/// must still be running well past 5 s on the unfixed code for
/// the control to trip.
#[test]
fn stdin_eof_after_slow_comp_call_still_delivers_the_response() {
    use std::io::{BufRead, BufReader, Write};
    use std::sync::mpsc;
    use torori::audio::{WavData, encode_wav};

    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("torori-contract-eof-{}-{n}", std::process::id()));
    let data = format!("{}/data", env!("CARGO_MANIFEST_DIR"));
    // A 4 s voice-like base tone on disk (file base + sfx layer:
    // the lawful comp shape, no library fixture needed). Length
    // is the lever: the cleanup + gate chain must keep the
    // handler in flight past rmcp's 5 s EOF drain (see above).
    let tone: Vec<f32> = (0..192_000)
        .map(|i| 0.3 * (2.0 * std::f64::consts::PI * 210.0 * i as f64 / 48_000.0).sin() as f32)
        .collect();
    let voice = root.join("voice.wav");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        &voice,
        encode_wav(&WavData {
            sample_rate: 48_000,
            channels: 1,
            samples: tone,
        }),
    )
    .unwrap();

    // --profile full: the default launch serves the core profile
    // only (D-934), which does not serve torori_comp_assemble;
    // the F11 mechanism under test needs the comp tool served.
    let mut child = Command::new(env!("CARGO_BIN_EXE_torori"))
        .args([
            "--data",
            &data,
            "--root",
            root.to_str().unwrap(),
            "--profile",
            "full",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn torori");
    let mut stdin = child.stdin.take().unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in stdout.lines() {
            match line {
                Ok(l) => {
                    if tx.send(l).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    let send = |stdin: &mut ChildStdin, frame: &Value| {
        writeln!(stdin, "{}", serde_json::to_string(frame).unwrap()).unwrap();
        stdin.flush().unwrap();
    };
    let mut params = json!({"name": "torori_comp_assemble", "arguments": {
        "asset_id": "comp.eof",
        "base": {"kind": "file", "path": voice.to_str().unwrap()},
        "layers": [{"kind": "sfx", "instrument": "room_tone", "seed": 4,
                    "duration_sec": 4.0, "gain_db": -20.0}],
        "cleanup": true
    }});
    params
        .as_object_mut()
        .unwrap()
        .insert("_meta".into(), meta());
    send(
        &mut stdin,
        &json!({"id": 1, "jsonrpc": "2.0", "method": "server/discover", "params": {"_meta": meta()}}),
    );
    send(
        &mut stdin,
        &json!({"id": 2, "jsonrpc": "2.0", "method": "tools/call", "params": params}),
    );
    // The defect's trigger: stdin EOF while the comp is in flight.
    drop(stdin);

    let deadline = Duration::from_secs(300);
    let mut comp_resp: Option<Value> = None;
    while comp_resp.is_none() {
        let line = rx
            .recv_timeout(deadline)
            .expect("comp response must arrive even after stdin EOF (F11)");
        let frame: Value = serde_json::from_str(line.trim()).expect("JSON frame");
        if frame["id"] == json!(2) {
            comp_resp = Some(frame);
        }
    }
    let resp = comp_resp.unwrap();
    assert_ne!(resp["result"]["isError"], true, "comp call: {resp}");
    let text = resp["result"]["content"][0]["text"].as_str().unwrap();
    let payload: Value = serde_json::from_str(text).unwrap();
    assert_eq!(payload["asset_id"], "comp.eof", "payload: {payload}");
    assert!(
        root.join("assets/comp.eof/comp.wav").exists(),
        "comp.wav written under the state root"
    );
    // After the drained response, the server exits cleanly on EOF.
    let start = std::time::Instant::now();
    loop {
        match child.try_wait().unwrap() {
            Some(status) => {
                assert!(status.success(), "clean exit after EOF drain: {status}");
                break;
            }
            None => {
                assert!(
                    start.elapsed() < Duration::from_secs(30),
                    "server must exit after stdin EOF once responses drain"
                );
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn oversized_line_is_refused_not_fatal() {
    let mut s = spawn();
    let big = "x".repeat(4 * 1024 * 1024 + 16);
    s.send_raw(&format!("{{\"id\":1,\"pad\":\"{big}\"}}"));
    let resp = s.read();
    assert_eq!(resp["error"]["code"], -32700, "oversized: {resp}");
    let list = s.request(2, "tools/list", json!({}));
    assert!(list["result"]["tools"].is_array(), "still up: {list}");
}

// ── D-934 tool profiles, wire level ─────────────────────────────

fn tool_names(list: &Value) -> Vec<&str> {
    list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect()
}

#[test]
fn default_profile_serves_only_the_core_surface() {
    let mut s = spawn();
    let list = s.request(1, "tools/list", json!({}));
    assert_eq!(
        tool_names(&list),
        vec![
            "torori_status",
            "torori_catalogue_search",
            "torori_catalogue_get",
            "torori_catalogue_stats",
            "torori_catalogue_transition",
        ]
    );
}

#[test]
fn non_profile_tool_is_unknown_to_the_process() {
    let mut s = spawn();
    let resp = s.call(1, "torori_sfx_render", json!({"instrument": "impact"}));
    assert_eq!(resp["error"]["code"], -32602, "non-profile call: {resp}");
    assert!(
        resp["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unknown tool")
    );
    // A core tool in the same session still answers.
    let resp = s.call(2, "torori_status", json!({}));
    assert_ne!(resp["result"]["isError"], true, "status call: {resp}");
}

#[test]
fn profile_argument_and_env_select_packs_with_argument_winning() {
    let mut s = spawn_with(&["--profile", "bundles"], &[]);
    let list = s.request(1, "tools/list", json!({}));
    assert_eq!(tool_names(&list).len(), 10, "bundles list: {list}");
    assert!(tool_names(&list).contains(&"torori_pair_validate"));

    let mut s = spawn_with(&[], &[("TORORI_TOOL_PROFILE", "voice")]);
    let list = s.request(1, "tools/list", json!({}));
    assert_eq!(tool_names(&list).len(), 9, "voice list: {list}");
    let status = s.call(2, "torori_status", json!({}));
    assert_eq!(Session::payload(&status)["tool_profile"], "core+voice");

    let mut s = spawn_with(&["--profile", "sfx"], &[("TORORI_TOOL_PROFILE", "voice")]);
    let list = s.request(1, "tools/list", json!({}));
    assert_eq!(tool_names(&list).len(), 6, "arg-over-env list: {list}");
    assert!(tool_names(&list).contains(&"torori_sfx_render"));
}

#[test]
fn config_file_selects_a_pack() {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let config = std::env::temp_dir().join(format!(
        "torori-contract-config-{}-{n}.toml",
        std::process::id()
    ));
    std::fs::write(&config, "tool_profile = \"library\"\n").unwrap();
    let mut s = spawn_with(&["--config", config.to_str().unwrap()], &[]);
    let list = s.request(1, "tools/list", json!({}));
    assert_eq!(tool_names(&list).len(), 9, "config list: {list}");
    assert!(tool_names(&list).contains(&"torori_library_search"));
    let _ = std::fs::remove_file(&config);
}

#[test]
fn unknown_pack_launch_fails_closed() {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("torori-failclosed-{}-{n}", std::process::id()));
    let data = format!("{}/data", env!("CARGO_MANIFEST_DIR"));
    let output = Command::new(env!("CARGO_BIN_EXE_torori"))
        .args([
            "--data",
            &data,
            "--root",
            root.to_str().unwrap(),
            "--profile",
            "voic",
        ])
        .env_remove("TORORI_TOOL_PROFILE")
        .env_remove("TORORI_CONFIG")
        .stdin(Stdio::null())
        .output()
        .expect("run torori with an unknown pack");
    assert!(!output.status.success(), "status: {}", output.status);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("configuration_invalid"), "stderr: {stderr}");
    assert!(stderr.contains("unknown pack 'voic'"), "stderr: {stderr}");
    assert!(
        stderr.contains("valid: core, full, bundles, comp, enhance, library, sfx, vc, voice"),
        "stderr: {stderr}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
