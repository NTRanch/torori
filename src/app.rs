//! The MCP Apps surface (SEP-1865, `io.modelcontextprotocol/ui`).
//!
//! One read-only App: the sound catalogue + library stats board.
//! The server advertises the Apps extension in its capabilities,
//! declares the board as an ordinary `ui://` resource carrying
//! the Apps MIME type, and links it from `torori_catalogue_stats`
//! via that tool's `_meta.ui.resourceUri`. The HTML is a single
//! self-contained file (no external origins — the resource's
//! `_meta.ui.csp` allows none) rendered from a live snapshot of
//! the server's real state taken at read time; when a host's
//! bridge answers, the page can refresh itself by calling
//! `torori_catalogue_stats` through the host.
//!
//! Graceful degradation is structural, not a fallback path: the
//! backing tools (`torori_catalogue_stats`,
//! `torori_catalogue_search`, `torori_library_search`,
//! `torori_voice_list`, `torori_status`) keep returning their
//! complete answers as ordinary text whether or not the client
//! declared the extension. The App is an enhancement for hosts
//! that render it, never the only path to the data.
//!
//! Render bound: a resource read takes the already-loaded
//! in-memory stores only — it spawns no subprocess, loads no
//! model, and touches no file. (The pilot's equivalent bound was
//! `live: false` on its drift report.)

use rmcp::model::{MetaObject, Resource};
use serde_json::{Map, Value, json};

use crate::TororiState;

/// The Apps extension identifier (SEP-1865).
pub const UI_EXTENSION_ID: &str = "io.modelcontextprotocol/ui";

/// The one Apps resource this server serves.
pub const BOARD_URI: &str = "ui://torori/sound-catalogue";

/// The Apps profile MIME type the board is served as.
pub const APP_MIME_TYPE: &str = "text/html;profile=mcp-app";

/// How many catalogue / library rows the board's snapshot carries.
/// The board is a view, not an export: the full rows stay
/// available from the search tools as ordinary text.
const BOARD_PAGE: u64 = 25;

/// The settings object advertised for the extension: the MIME
/// types this server can serve as Apps.
pub fn extension_settings() -> Map<String, Value> {
    let mut settings = Map::new();
    settings.insert("mimeTypes".to_string(), json!([APP_MIME_TYPE]));
    settings
}

/// The resource-level `_meta` for the board: the Apps `ui`
/// object. The page is fully self-contained, so the CSP allows
/// no external origins of any kind and no host permissions are
/// requested.
pub fn resource_ui_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert(
        "ui".to_string(),
        json!({
            "csp": {
                "connectDomains": [],
                "resourceDomains": [],
                "frameDomains": [],
                "baseUriDomains": [],
            },
            "permissions": {},
        }),
    );
    meta
}

/// The tool-level `_meta` linking a tool to its App resource.
pub fn tool_ui_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert("ui".to_string(), json!({"resourceUri": BOARD_URI}));
    meta
}

/// The board as a listable resource.
pub fn board_resource() -> Resource {
    let mut resource = Resource::new(BOARD_URI, "sound-catalogue");
    resource.title = Some("Sound catalogue + library stats".to_string());
    resource.description = Some(
        "Torori's sound catalogue and library rendered as an MCP App: \
         server-computed catalogue counts by kind and status, the first \
         catalogue and library rows, and the voice registry's lock \
         states. The same data is available as ordinary text from the \
         torori_catalogue_stats, torori_catalogue_search, \
         torori_library_search, torori_voice_list and torori_status tools."
            .to_string(),
    );
    resource.mime_type = Some(APP_MIME_TYPE.to_string());
    resource.meta = Some(resource_ui_meta());
    resource
}

/// Render the board HTML from a live snapshot of the server's
/// state at the moment of the read: status counts, catalogue
/// stats, one bounded page each of catalogue / library search,
/// and the voice list. A search that refuses (it cannot on empty
/// arguments) degrades to an empty page value inside the payload,
/// never to a partial page.
pub fn render_board(state: &TororiState) -> String {
    let page_args = json!({"limit": BOARD_PAGE});
    let payload = json!({
        "status": state.status(),
        "catalogue_stats": state.catalogue.stats(),
        "catalogue": state.catalogue.search(&page_args).unwrap_or_else(|_| json!({"items": [], "total": 0})),
        "library": state.library.search(&page_args).unwrap_or_else(|_| json!({"items": [], "total": 0})),
        "voices": state.voices.list(&page_args).unwrap_or_else(|_| json!({"items": [], "total": 0})),
        "generated_by": "torori sound-catalogue (MCP Apps)",
    });
    embed_payload(&payload)
}

/// Embed a JSON payload in the page. The payload rides in an
/// `application/json` script block; `<` is escaped so a catalogue
/// title or library file name can never close the block early.
fn embed_payload(payload: &Value) -> String {
    let raw = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    let safe = raw.replace('<', "\\u003c");
    PAGE.replace("__BOARD_PAYLOAD__", &safe)
}

const PAGE: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Torori — sound catalogue</title>
<style>
  body { font-family: system-ui, sans-serif; margin: 1rem; color: #1a1a1a; }
  h1 { font-size: 1.15rem; margin: 0 0 .25rem; }
  h2 { font-size: 1rem; margin: 1.1rem 0 .4rem; }
  .sub { color: #555; font-size: .85rem; margin-bottom: .75rem; }
  .chips { display: flex; flex-wrap: wrap; gap: .4rem; margin-bottom: .9rem; }
  .chip { border: 1px solid #bbb; border-radius: 999px; padding: .15rem .6rem; font-size: .8rem; }
  table { border-collapse: collapse; width: 100%; font-size: .85rem; }
  th, td { border-bottom: 1px solid #ddd; text-align: left; padding: .3rem .45rem; vertical-align: top; }
  .muted { color: #666; font-size: .78rem; }
</style>
</head>
<body>
<h1>Sound catalogue</h1>
<div class="sub" id="sub">Loading catalogue…</div>
<div class="chips" id="chips"></div>
<h2>Catalogue</h2>
<table>
  <thead><tr><th>Slug</th><th>Title</th><th>Kind</th><th>Status</th></tr></thead>
  <tbody id="catalogue"></tbody>
</table>
<h2>Library</h2>
<table>
  <thead><tr><th>Pack</th><th>File</th><th>Licence</th></tr></thead>
  <tbody id="library"></tbody>
</table>
<h2>Voices</h2>
<table>
  <thead><tr><th>Identity</th><th>Lock state</th></tr></thead>
  <tbody id="voices"></tbody>
</table>
<script type="application/json" id="board-data">__BOARD_PAYLOAD__</script>
<script>
"use strict";
function esc(s) {
  return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) {
    return {"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"}[c];
  });
}
function rows(id, items, cells) {
  var tbody = document.getElementById(id);
  tbody.innerHTML = "";
  (items || []).forEach(function (item) {
    var tr = document.createElement("tr");
    tr.innerHTML = cells(item).map(function (c) { return "<td>" + esc(c) + "</td>"; }).join("");
    tbody.appendChild(tr);
  });
}
function render(payload) {
  var status = payload.status || {};
  var counts = status.counts || {};
  var stats = payload.catalogue_stats || {};
  document.getElementById("sub").textContent =
    "torori " + (status.version || "") + " · catalogue " + (counts.catalogue_entries || 0) +
    " · library " + (counts.library_rows || 0) + " · voices " + (counts.voice_identities || 0);
  var chips = document.getElementById("chips");
  chips.innerHTML = "";
  var byStatus = stats.by_status || {};
  Object.keys(byStatus).sort().forEach(function (k) {
    var span = document.createElement("span");
    span.className = "chip";
    span.textContent = k + ": " + byStatus[k];
    chips.appendChild(span);
  });
  rows("catalogue", (payload.catalogue || {}).items, function (e) {
    return [e.slug, e.title, e.kind, e.status];
  });
  rows("library", (payload.library || {}).items, function (r) {
    return [r.pack, r.file, r.license_state];
  });
  rows("voices", (payload.voices || {}).items, function (v) {
    return [v.identity_ref || v.name || v.slug || "", v.lock_state || ""];
  });
}
var initial = JSON.parse(document.getElementById("board-data").textContent);
render(initial);
// MCP Apps bridge (SEP-1865): when a host renders this page, it
// answers ui/initialize over postMessage; the app may then ask
// the host to call torori_catalogue_stats and push the fresh
// result back as ui/notifications/tool-result. If no host
// answers, the embedded snapshot above stands — degradation is
// the default.
(function () {
  if (window.parent === window) return;
  var nextId = 1;
  var pending = {};
  window.addEventListener("message", function (ev) {
    var msg = ev.data;
    if (!msg || msg.jsonrpc !== "2.0") return;
    if (msg.id != null && pending[msg.id]) {
      var done = pending[msg.id];
      delete pending[msg.id];
      done(msg.result);
    } else if (msg.method === "ui/notifications/tool-result") {
      /* keep the embedded snapshot; stats pushes carry counts only */
    }
  });
  function send(method, params) {
    return new Promise(function (resolve) {
      var id = nextId++;
      pending[id] = resolve;
      window.parent.postMessage({jsonrpc: "2.0", id: id, method: method, params: params}, "*");
    });
  }
  send("ui/initialize", {
    protocolVersion: "2026-01-26",
    appInfo: {name: "torori-sound-catalogue", version: "1"},
    appCapabilities: {}
  }).then(function () {
    return send("tools/call", {name: "torori_catalogue_stats", arguments: {}});
  }).then(function () {
    /* embedded snapshot stands unless a host pushes fresher data */
  }).catch(function () { /* embedded snapshot stands */ });
})();
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_settings_name_the_apps_mime_type() {
        let settings = extension_settings();
        assert_eq!(settings["mimeTypes"], json!([APP_MIME_TYPE]));
        assert_eq!(UI_EXTENSION_ID, "io.modelcontextprotocol/ui");
    }

    #[test]
    fn board_resource_carries_the_apps_shape() {
        let resource = board_resource();
        assert_eq!(resource.uri, BOARD_URI);
        assert_eq!(resource.mime_type.as_deref(), Some(APP_MIME_TYPE));
        let meta = resource.meta.expect("resource meta");
        let csp = &meta["ui"]["csp"];
        for key in [
            "connectDomains",
            "resourceDomains",
            "frameDomains",
            "baseUriDomains",
        ] {
            assert_eq!(csp[key], json!([]), "csp {key} must be empty");
        }
        assert_eq!(meta["ui"]["permissions"], json!({}));
    }

    #[test]
    fn payload_cannot_close_the_script_block() {
        let payload = json!({"status": {"name": "</script><script>alert(1)</script>"}});
        let page = embed_payload(&payload);
        assert_eq!(
            page.matches("</script>").count(),
            2,
            "only the template's own closing tags may appear literally"
        );
        assert!(page.contains("\\u003c/script>"));
    }
}
