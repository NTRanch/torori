//! torori — the NTRanch estate sound MCP (stdio).
//!
//! Serves the TORORI catalogue, the OpenNSFW library lane under
//! its licence-state gate, GAP5 pair validation + cue-bundle
//! ingest, and the audio generation lanes (Qwen3-TTS voice,
//! deterministic DSP SFX, Route C comp). Every output is a file
//! plus metrics — this binary contains no audio playback path of
//! any kind (the AUDIO SILENCE RULE, build brief §5).
//!
//! As of its first build (D-113/D-137) this server runs on rmcp,
//! the official Rust MCP SDK, and speaks the modern protocol era
//! only (2026-07-28): sessions open with `server/discover` and
//! every request carries its protocol version in `_meta` — there
//! is no `initialize` handshake. Legacy contact is refused at the
//! stdio front door (see `guard`) with the typed `-32022`
//! unsupported-version error.
//!
//! Usage: `torori [--data <dir>] [--root <dir>] [--profile <spec>]
//! [--config <file>]`
//! - `--data`: shipped data tree (catalogue/pairs/voices);
//!   defaults to `$TORORI_DATA_DIR`, then the first of an
//!   installed `../data`, the build tree's `data/`, or `./data`
//!   that actually holds the shipped catalogue file (see
//!   `state::data_dir_candidates`).
//! - `--root`: writable state tree; defaults to `$TORORI_ROOT` or
//!   `$XDG_DATA_HOME/torori` (`~/.local/share/torori`).
//! - `--profile`: tool profile spec (D-934, see `profile`):
//!   `core` (default), `full`, or a comma-separated pack list.
//!   Precedence: `--profile` → `$TORORI_TOOL_PROFILE` → the
//!   config file's `tool_profile` → `core`. An unknown pack is a
//!   typed `configuration_invalid` startup error — the server
//!   never falls back to a wider surface.
//! - `--config`: launch config file (its `tool_profile` key is
//!   the one key read); defaults to `$TORORI_CONFIG`, or
//!   `$XDG_CONFIG_HOME/torori/torori.toml` when that file exists.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use rmcp::ServiceExt;
use rmcp::transport::async_rw::AsyncRwTransport;
use tokio::sync::Mutex;
use torori::TororiState;
use torori::error::TororiError;
use torori::guard;
use torori::profile::ToolProfile;
use torori::server::TororiServer;
use torori::state::Paths;

/// Duplex buffer between the era guard and the SDK service.
/// Request lines can reach the 4 MiB line bound; the SDK consumes
/// incrementally, so this only needs to cover response bursts.
const DUPLEX_BUFFER_BYTES: usize = 1024 * 1024;

fn parse_paths(args: &[String]) -> Paths {
    let mut data: Option<PathBuf> = None;
    let mut root: Option<PathBuf> = None;
    let mut argv = args.iter();
    while let Some(arg) = argv.next() {
        match arg.as_str() {
            "--data" => data = argv.next().map(PathBuf::from),
            "--root" => root = argv.next().map(PathBuf::from),
            // Consumed by the profile resolution in main; the
            // values are not paths.
            "--profile" | "--config" => {
                argv.next();
            }
            other => eprintln!("torori: ignoring unknown arg {other}"),
        }
    }
    Paths::resolve(data, root)
}

/// The value of the first occurrence of `flag` in `args`.
/// A flag with no following value is a typed
/// `configuration_invalid` error, never a silent default.
fn flag_value(args: &[String], flag: &str) -> Result<Option<String>, TororiError> {
    let mut argv = args.iter();
    while let Some(arg) = argv.next() {
        if arg == flag {
            return match argv.next() {
                Some(value) => Ok(Some(value.clone())),
                None => Err(TororiError::new(
                    "configuration_invalid",
                    format!("{flag} requires a value"),
                )),
            };
        }
    }
    Ok(None)
}

/// Resolve the launch tool profile (D-934 precedence):
/// `--profile` → `$TORORI_TOOL_PROFILE` → config `tool_profile`
/// → `core`. The config file is named by `--config`, else
/// `$TORORI_CONFIG`, else the default config path when it
/// exists; a named-but-unreadable or invalid config fails
/// closed, as does any invalid spec at any precedence level.
fn resolve_launch_profile(args: &[String]) -> Result<ToolProfile, TororiError> {
    let arg_spec = flag_value(args, "--profile")?;
    let env_spec = std::env::var_os(torori::profile::PROFILE_ENV_VAR)
        .map(|value| value.to_string_lossy().into_owned());
    let explicit_config = flag_value(args, "--config")?
        .map(PathBuf::from)
        .or_else(|| std::env::var_os(torori::profile::CONFIG_ENV_VAR).map(PathBuf::from));
    let config_path = match explicit_config {
        Some(path) => Some(path),
        None => torori::profile::default_config_path().filter(|path| path.is_file()),
    };
    let config_spec = match config_path {
        Some(path) => torori::profile::load_config(&path)?.tool_profile,
        None => None,
    };
    ToolProfile::resolve(
        arg_spec.as_deref(),
        env_spec.as_deref(),
        config_spec.as_deref(),
    )
}

/// Wire the pieces together: the guard owns stdio, the SDK
/// service sits behind an in-process duplex, and a pump copies
/// its responses back to stdout through the same lock the guard
/// writes with.
async fn run(paths: Paths, profile: ToolProfile) -> std::io::Result<()> {
    let mut state = TororiState::load(paths)
        .map_err(|e| std::io::Error::other(format!("torori: state load failed: {e}")))?;
    state.tool_profile = profile.spec_string();
    let (client_side, server_side) = tokio::io::duplex(DUPLEX_BUFFER_BYTES);
    let (server_read, server_write) = tokio::io::split(server_side);
    let (client_read, client_write) = tokio::io::split(client_side);
    let stdout: guard::SharedStdout = Arc::new(Mutex::new(tokio::io::stdout()));

    let ordering = guard::Ordering::new();
    let handler = TororiServer::new(state, profile);
    let serve = tokio::spawn(async move {
        let transport = AsyncRwTransport::new_server(server_read, server_write);
        match handler.serve(transport).await {
            Ok(running) => running
                .waiting()
                .await
                .map(|_| ())
                .map_err(|e| std::io::Error::other(e.to_string())),
            // The client closed the connection before selecting a
            // lifecycle (a probe, a spawn check, a client that only
            // ever wanted the refusal): bare EOF is a clean end of
            // session.
            Err(rmcp::service::ServerInitializeError::ConnectionClosed(_)) => Ok(()),
            Err(e) => Err(std::io::Error::other(e.to_string())),
        }
    });
    let mut pump = tokio::spawn(guard::pump(
        client_read,
        Arc::clone(&stdout),
        Arc::clone(&ordering),
    ));

    // When stdin reaches EOF the guard shuts the duplex write
    // side down, which ends the SDK service; the pump wait is
    // bounded as a backstop so a wedged pump cannot hang exit.
    let guard_result = guard::run(tokio::io::stdin(), client_write, stdout, ordering).await;
    let serve_result = match serve.await {
        Ok(result) => result,
        Err(e) => Err(std::io::Error::other(e.to_string())),
    };
    if tokio::time::timeout(std::time::Duration::from_secs(2), &mut pump)
        .await
        .is_err()
    {
        pump.abort();
    }
    guard_result.and(serve_result)
}

/// Maintenance verb: `torori backfill-voice-pack --tree <dir>
/// [--root <dir>] [--pack <name>]` — walk the staged OpenNSFW
/// voice tree read-only and build the library INDEX into the
/// state root (brief T2). Prints the report as JSON; the tree is
/// never modified.
fn backfill_verb(args: &[String]) -> ExitCode {
    let mut tree: Option<PathBuf> = None;
    let mut pack = "opennsfw-voice".to_string();
    let mut argv = args.iter();
    while let Some(arg) = argv.next() {
        match arg.as_str() {
            "--tree" => tree = argv.next().map(PathBuf::from),
            "--pack" => {
                if let Some(p) = argv.next() {
                    pack = p.clone();
                }
            }
            _ => {}
        }
    }
    let Some(tree) = tree else {
        eprintln!("torori backfill-voice-pack: --tree <dir> is required");
        return ExitCode::FAILURE;
    };
    let paths = parse_paths(args);
    if let Err(e) = paths.ensure_state_dirs() {
        eprintln!("torori backfill-voice-pack: {e}");
        return ExitCode::FAILURE;
    }
    match torori::library::backfill_voice_pack(&paths, &tree, &pack) {
        Ok((_store, report)) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("torori backfill-voice-pack: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Maintenance verb: `torori ingest-library-index --tree <dir>
/// [--root <dir>]` — import a staged pack's INDEX.tsv (the §5
/// catalogue of record) into the library lane of the state root,
/// replacing that pack's previously ingested rows. Prints the
/// report as JSON; the pack tree is never modified.
fn ingest_library_index_verb(args: &[String]) -> ExitCode {
    let mut tree: Option<PathBuf> = None;
    let mut argv = args.iter();
    while let Some(arg) = argv.next() {
        if arg.as_str() == "--tree" {
            tree = argv.next().map(PathBuf::from);
        }
    }
    let Some(tree) = tree else {
        eprintln!("torori ingest-library-index: --tree <dir> is required");
        return ExitCode::FAILURE;
    };
    let paths = parse_paths(args);
    if let Err(e) = paths.ensure_state_dirs() {
        eprintln!("torori ingest-library-index: {e}");
        return ExitCode::FAILURE;
    }
    match torori::library::ingest_index_tsv(&paths, &tree) {
        Ok((_store, report)) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("torori ingest-library-index: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Maintenance verb: `torori ingest-voice-records --records
/// <dir> --packs-root <dir> --out <dir>` — validate the
/// `voice-record/1` records in <dir>, re-hash every cited
/// artefact under the packs root (fail-closed), and write the
/// VoiceIdentity registry (`identities.ron`), the records
/// index, and the torogao-author seam snapshot into <out>.
/// Prints the report as JSON; the records and packs are never
/// modified.
fn ingest_voice_records_verb(args: &[String]) -> ExitCode {
    let mut records: Option<PathBuf> = None;
    let mut packs_root: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut argv = args.iter();
    while let Some(arg) = argv.next() {
        match arg.as_str() {
            "--records" => records = argv.next().map(PathBuf::from),
            "--packs-root" => packs_root = argv.next().map(PathBuf::from),
            "--out" => out = argv.next().map(PathBuf::from),
            _ => {}
        }
    }
    let (Some(records), Some(packs_root), Some(out)) = (records, packs_root, out) else {
        eprintln!(
            "torori ingest-voice-records: --records <dir>, --packs-root <dir> and --out <dir> are all required"
        );
        return ExitCode::FAILURE;
    };
    let outcome = match torori::voice_record::ingest(&records, Some(&packs_root)) {
        Ok(outcome) => outcome,
        Err(e) => {
            eprintln!("torori ingest-voice-records: {e}");
            return ExitCode::FAILURE;
        }
    };
    let registry_ron = match outcome.registry.to_ron() {
        Ok(text) => text,
        Err(e) => {
            eprintln!("torori ingest-voice-records: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = std::fs::create_dir_all(&out) {
        eprintln!(
            "torori ingest-voice-records: cannot create {}: {e}",
            out.display()
        );
        return ExitCode::FAILURE;
    }
    let writes = [
        ("identities.ron", registry_ron),
        ("records-index.json", outcome.index_json.clone()),
        ("registry-snapshot.ron", outcome.snapshot_ron.clone()),
    ];
    for (name, text) in &writes {
        if let Err(e) = std::fs::write(out.join(name), text) {
            eprintln!("torori ingest-voice-records: cannot write {name}: {e}");
            return ExitCode::FAILURE;
        }
    }
    let report = serde_json::json!({
        "ingested": outcome.records.len(),
        "identities": outcome.records.iter().map(|r| serde_json::json!({
            "identity_ref": r.identity_ref,
            "lock_state": r.lock_state.as_str(),
            "freeze_sha256": r.freeze_sha256,
        })).collect::<Vec<_>>(),
    });
    println!("{report}");
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    // A config file that exists but does not parse refuses every
    // launch shape (see fileconfig): configuration is never
    // guessed at.
    if let Err(e) = torori::fileconfig::load() {
        eprintln!("torori: {e}");
        return ExitCode::FAILURE;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("backfill-voice-pack") {
        return backfill_verb(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("ingest-library-index") {
        return ingest_library_index_verb(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("ingest-voice-records") {
        return ingest_voice_records_verb(&args[1..]);
    }
    let profile = match resolve_launch_profile(&args) {
        Ok(profile) => profile,
        Err(e) => {
            eprintln!("torori: {e}");
            return ExitCode::FAILURE;
        }
    };
    let paths = parse_paths(&args);
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("torori: cannot start runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(run(paths, profile)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("torori: serve loop ended: {e}");
            ExitCode::FAILURE
        }
    }
}
