// Machine-readable CLI for AI agents. One JSON object per line on stdout,
// errors on stderr, exit 0 on success / 1 on failure. No new dependency:
// output is built with serde_json::json! from library.rs public structs.
//
// Read commands are always available. Write commands require either the
// GPHOTOS_AGENT_WRITE=1 env var or --allow-write, so a read-only agent can
// never mutate the library by accident.

use crate::library;
use serde_json::{json, Value};

// A refused RPC (Google status [7]) usually means a stale cached `at` token.
// Return this sentinel from dispatch so run() can drop the cache and retry once
// with a freshly captured session instead of reporting a false "empty" result.
const RPC_FAIL: i32 = 2;

fn ok(command: &str, data: Value) -> i32 {
    println!("{}", json!({"ok": true, "command": command, "data": data}));
    0
}

fn err(command: &str, message: &str) -> i32 {
    eprintln!("{}", json!({"ok": false, "command": command, "error": message}));
    1
}

fn rpc_fail() -> i32 {
    RPC_FAIL // silent: run() retries once, then prints the error
}

fn item_json(i: &library::MediaItem) -> Value {
    json!({
        "media_key": i.media_key,
        "dedup_key": i.dedup_key,
        "title": i.title,
        "ts": i.ts,
        "is_video": i.is_video,
        "is_favorite": i.is_favorite,
        "w": i.w,
        "h": i.h,
        "duration_ms": i.duration_ms,
    })
}

fn items_json(items: &[library::MediaItem], next: Option<String>) -> Value {
    json!({
        "items": items.iter().map(item_json).collect::<Vec<_>>(),
        "count": items.len(),
        "next_page_token": next,
    })
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|p| args.get(p + 1))
        .filter(|v| !v.starts_with('-'))
        .cloned()
}

fn keys(args: &[String]) -> Vec<String> {
    arg(args, "--keys")
        .map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

fn limit(args: &[String]) -> Option<usize> {
    arg(args, "--limit").and_then(|v| v.parse().ok())
}

fn dedup_keys(s: &library::Session, media_keys: &[String]) -> Vec<String> {
    // The UI keeps dedup keys in lib_items; headless has no App state, so
    // resolve from a list scan and fall back to the media key itself.
    let mut all: Vec<library::MediaItem> = Vec::new();
    for view in 1..=4u8 {
        let page = match view {
            1 => library::recent(s, None),
            2 => library::archive(s, None),
            3 => library::favorites(s, None),
            _ => library::trash(s, None),
        };
        all.extend(page.0);
    }
    media_keys.iter().map(|k| {
        all.iter().find(|i| i.media_key == *k)
            .map(|i| i.dedup_key.clone())
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| k.clone())
    }).collect()
}

// Resolve media keys to full items (with thumb URLs) via the same
// first-page scans dedup_keys uses. Keys outside those pages are reported
// missing rather than guessed at.
fn find_items(s: &library::Session, media_keys: &[String]) -> Vec<library::MediaItem> {
    let want: std::collections::HashSet<&str> = media_keys.iter().map(|k| k.as_str()).collect();
    let mut found = Vec::new();
    for view in 1..=4u8 {
        let page = match view {
            1 => library::recent(s, None),
            2 => library::archive(s, None),
            3 => library::favorites(s, None),
            _ => library::trash(s, None),
        };
        for it in page.0 {
            if want.contains(it.media_key.as_str()) {
                found.push(it);
            }
        }
    }
    found
}

fn write_allowed(args: &[String]) -> bool {
    std::env::var("GPHOTOS_AGENT_WRITE").map(|v| v == "1").unwrap_or(false)
        || args.iter().any(|a| a == "--allow-write")
}

fn no_session(command: &str) -> i32 {
    err(command, "no Google Photos session — sign in first")
}

fn capture_session() -> Option<library::Session> {
    // Use the SAME selected identity as the GUI. Session::capture() is the
    // legacy authuser=0 probe; on a multi-account browser it often lands on a
    // different account and its RPCs are refused with status [7].
    let jar = crate::setting("selected_jar", "");
    let email = crate::setting("selected_email", "");
    let s = if !jar.is_empty() && !email.is_empty() {
        library::Session::capture_identity(&jar, &email)
    } else {
        None
    }.or_else(|| library::Session::capture());
    s
}

fn forced_capture_session() -> Option<library::Session> {
    // cache-first revalidation returns an empty HTML shell here, so it silently
    // keeps a stale token. Drop the cache to force a full fresh capture loop.
    let jar = crate::setting("selected_jar", "");
    let email = crate::setting("selected_email", "");
    if !jar.is_empty() && !email.is_empty() {
        library::invalidate_session(&jar, &email);
    }
    capture_session()
}

fn dispatch(s: &library::Session, command: &str, argv: &[String]) -> i32 {
    match command {
        "status" => {
            let reg = library::load_registry();
            ok(command, json!({
                "app": "gphotos",
                "version": env!("CARGO_PKG_VERSION"),
                "account": s.email,
                "session": "ok",
                "accounts": reg.iter().map(|a| json!({"jar": a.jar, "email": a.email, "hidden": a.hidden})).collect::<Vec<_>>(),
                "write_enabled": write_allowed(argv),
            }))
        }
        "list" => {
            let view = arg(argv, "--view").unwrap_or_else(|| "recent".into());
            let page = arg(argv, "--page");
            let (items, next) = match view.as_str() {
                "recent" => library::recent(s, page.as_deref()),
                "archive" => library::archive(s, page.as_deref()),
                "favorites" => library::favorites(s, page.as_deref()),
                "trash" => library::trash(s, page.as_deref()),
                "locked" => library::locked(s, page.as_deref()),
                _ => return err(command, &format!("unknown view: {view}")),
            };
            if library::last_rpc_failed() { return rpc_fail(); }
            let (items, next) = match limit(argv) {
                Some(n) => (items.into_iter().take(n).collect::<Vec<_>>(), next),
                None => (items, next),
            };
            ok(command, json!({"view": view, "data": items_json(&items, next)}))
        }
        "find" | "search" => {
            let q = match arg(argv, "--query") {
                Some(q) => q,
                None => return err(command, "missing --query"),
            };
            let (items, next) = library::search(s, &q, arg(argv, "--page").as_deref());
            if library::last_rpc_failed() { return rpc_fail(); }
            ok(command, json!({"query": q, "data": items_json(&items, next)}))
        }
        "info" => {
            let k = keys(argv);
            if k.is_empty() { return err(command, "missing --keys"); }
            let infos = library::bulk_info(s, &k);
            if library::last_rpc_failed() { return rpc_fail(); }
            ok(command, json!({"items": infos.iter().map(|b| json!({
                "media_key": b.media_key, "filename": b.filename, "description": b.description,
                "size": b.size, "ts": b.timestamp, "takes_space": b.takes_up_space,
                "original_quality": b.original_quality, "source": b.source,
            })).collect::<Vec<_>>()}))
        }
        "quota" => match library::quota(s) {
            Some(q) => ok(command, json!({"used": q.used, "available": q.available, "gphotos": q.gphotos})),
            None => rpc_fail(),
        },
        "albums" => {
            let (albums, next) = library::albums(s, arg(argv, "--page").as_deref());
            if library::last_rpc_failed() { return rpc_fail(); }
            ok(command, json!({"albums": albums.iter().map(|a| json!({
                "key": a.key, "title": a.title, "count": a.count, "is_shared": a.is_shared,
            })).collect::<Vec<_>>(), "next_page_token": next}))
        }
        "album" => {
            let k = match arg(argv, "--key") {
                Some(k) => k,
                None => return err(command, "missing --key"),
            };
            let (items, next) = library::album_items(s, &k, arg(argv, "--page").as_deref());
            if library::last_rpc_failed() { return rpc_fail(); }
            let (items, next) = match limit(argv) {
                Some(n) => (items.into_iter().take(n).collect::<Vec<_>>(), next),
                None => (items, next),
            };
            ok(command, json!({"album_key": k, "data": items_json(&items, next)}))
        }
        "things" => {
            let t = library::things(s);
            if library::last_rpc_failed() { return rpc_fail(); }
            ok(command, json!({"groups": t.iter().map(|x| json!({
                "name": x.name, "is_place": x.is_place, "entity_id": x.entity_id,
            })).collect::<Vec<_>>()}))
        }
        "links" => {
            let (links, next) = library::links(s, arg(argv, "--page").as_deref());
            if library::last_rpc_failed() { return rpc_fail(); }
            ok(command, json!({"links": links.iter().map(|l| json!({"key": l.key, "count": l.count})).collect::<Vec<_>>(), "next_page_token": next}))
        }
        "favorite" | "unfavorite" => {
            if !write_allowed(argv) { return err(command, "write disabled — set GPHOTOS_AGENT_WRITE=1 or pass --allow-write"); }
            let k = keys(argv);
            if k.is_empty() { return err(command, "missing --keys"); }
            let dk = dedup_keys(s, &k);
            let on = command == "favorite";
            let changed = library::set_favorite(s, &dk, on);
            if changed { ok(command, json!({"changed": dk.len(), "favorite": on})) }
            else { err(command, "favorite RPC failed") }
        }
        "trash" | "restore" | "archive" | "unarchive" | "lock" | "unlock" => {
            if !write_allowed(argv) { return err(command, "write disabled — set GPHOTOS_AGENT_WRITE=1 or pass --allow-write"); }
            let k = keys(argv);
            if k.is_empty() { return err(command, "missing --keys"); }
            let dk = dedup_keys(s, &k);
            let done = match command {
                "trash" => library::set_trashed(s, &dk, true),
                "restore" => library::set_trashed(s, &dk, false),
                "archive" => library::set_archived(s, &dk, true),
                "unarchive" => library::set_archived(s, &dk, false),
                "lock" => library::lock_items(s, &dk),
                "unlock" => library::unlock_items(s, &dk),
                _ => false,
            };
            if done { ok(command, json!({"changed": dk.len()})) } else { err(command, "RPC failed") }
        }
        "download" => {
            if !write_allowed(argv) { return err(command, "write disabled — set GPHOTOS_AGENT_WRITE=1 or pass --allow-write"); }
            let k = keys(argv);
            if k.is_empty() { return err(command, "missing --keys"); }
            let clean = argv.iter().any(|a| a == "--clean");
            let zip_mode = argv.iter().any(|a| a == "--zip");
            let items = find_items(s, &k);
            if items.is_empty() {
                return err(command, "none of the keys were found in the first pages of recent/archive/favorites/trash");
            }
            let found_keys: std::collections::HashSet<&str> = items.iter().map(|i| i.media_key.as_str()).collect();
            let missing: Vec<String> = k.iter().filter(|x| !found_keys.contains(x.as_str())).cloned().collect();
            let dir = arg(argv, "--out").map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    dirs::download_dir().unwrap_or_else(std::env::temp_dir).join("gphotos-export")
                });
            let _ = std::fs::create_dir_all(&dir);
            let infos = library::bulk_info(s, &k);
            let mut used = std::collections::HashSet::new();
            let (mut saved, mut failed) = (Vec::new(), Vec::new());
            let mut entries: Vec<(String, std::path::PathBuf)> = Vec::new();
            for (idx, it) in items.iter().enumerate() {
                let raw = infos.iter().find(|b| b.media_key == it.media_key)
                    .map(|b| b.filename.as_str())
                    .filter(|n| !n.is_empty())
                    .unwrap_or(it.media_key.as_str());
                let unique = crate::export_filename(raw, &it.media_key, it.is_video, &mut used);
                let suffix = if it.is_video { "=dv" } else { "=d" };
                // Streamed to disk (temp file for zip/clean, dest otherwise):
                // a 10 GB video must never sit whole in RAM.
                let dest = dir.join(&unique);
                let tmp = std::env::temp_dir()
                    .join(format!("gphotos-agentdl-{}-{idx}.bin", it.media_key));
                let staged = crate::fetch_media_to_file(&it.thumb, &library::fife_cookie_header(), suffix, &tmp);
                if !staged {
                    failed.push(it.media_key.clone());
                    continue;
                }
                if zip_mode {
                    if !it.is_video {
                        if let Ok(bytes) = std::fs::read(&tmp) {
                            let stripped = crate::strip_jpeg_metadata(&bytes).unwrap_or(bytes);
                            let _ = std::fs::write(&tmp, &stripped);
                        }
                    }
                    entries.push((unique, tmp));
                } else if clean && !it.is_video {
                    match std::fs::read(&tmp) {
                        Ok(bytes) => {
                            let stripped = crate::strip_jpeg_metadata(&bytes).unwrap_or(bytes);
                            if std::fs::write(&dest, &stripped).is_ok() {
                                saved.push(dest.to_string_lossy().into_owned());
                            } else {
                                failed.push(it.media_key.clone());
                            }
                        }
                        Err(_) => failed.push(it.media_key.clone()),
                    }
                    let _ = std::fs::remove_file(&tmp);
                } else if std::fs::rename(&tmp, &dest).is_ok() {
                    saved.push(dest.to_string_lossy().into_owned());
                } else {
                    failed.push(it.media_key.clone());
                    let _ = std::fs::remove_file(&tmp);
                }
            }
            if zip_mode {
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let dest = dir.join("gphotos-selection.zip");
                if crate::build_zip_files(&dest, &entries, ts) {
                    saved.push(dest.to_string_lossy().into_owned());
                } else {
                    failed.extend(entries.iter().map(|(n, _)| n.clone()));
                }
                for (_, tmp) in &entries {
                    let _ = std::fs::remove_file(tmp);
                }
                return ok(command, json!({"saved": saved, "failed": failed, "missing": missing, "dir": dir.to_string_lossy(), "clean": clean, "zip": true}));
            }
            ok(command, json!({"saved": saved, "failed": failed, "missing": missing, "dir": dir.to_string_lossy(), "clean": clean}))
        }
        "create-album" => {
            if !write_allowed(argv) { return err(command, "write disabled — set GPHOTOS_AGENT_WRITE=1 or pass --allow-write"); }
            let name = match arg(argv, "--name") { Some(n) => n, None => return err(command, "missing --name") };
            match library::create_album(s, &name) {
                Some(key) => ok(command, json!({"album_key": key, "title": name})),
                None => err(command, "create album failed"),
            }
        }
        "share" => {
            if !write_allowed(argv) { return err(command, "write disabled — set GPHOTOS_AGENT_WRITE=1 or pass --allow-write"); }
            let k = keys(argv);
            if k.is_empty() { return err(command, "missing --keys"); }
            match library::create_share_link(s, &k) {
                Some(url) => ok(command, json!({"url": url})),
                None => err(command, "share link failed"),
            }
        }
        "delete-forever" => {
            if !write_allowed(argv) { return err(command, "write disabled — set GPHOTOS_AGENT_WRITE=1 or pass --allow-write"); }
            let k = keys(argv);
            if k.is_empty() { return err(command, "missing --keys"); }
            // explicit confirm token must match the single media_key, mirroring
            // the UI's two-step warning for a destructive, unrecoverable action
            let confirm = arg(argv, "--confirm");
            if k.len() != 1 || confirm.as_deref() != Some(k[0].as_str()) {
                return err(command, "delete-forever needs exactly one --keys entry and --confirm <that same media_key>");
            }
            let dk = dedup_keys(s, &k);
            let ok1 = library::set_trashed(s, &dk, true);
            let ok2 = library::delete_forever(s, &dk);
            if ok1 && ok2 { ok(command, json!({"deleted": 1, "media_key": k[0]})) }
            else { err(command, "delete failed") }
        }
        other => err("agent", &format!("unknown command: {other}; run --agent help")),
    }
}

/// Dispatch an --agent command. Returns None when argv does not request it.
pub fn run(argv: &[String]) -> Option<i32> {
    let p = argv.iter().position(|a| a == "--agent")?;
    let command = argv.get(p + 1).map(String::as_str).unwrap_or("help");

    if command == "help" || command == "--help" || command == "-h" {
        println!("{}", json!({
            "ok": true,
            "command": "help",
            "data": {
                "commands": [
                    "status", "list", "find", "search", "info", "quota", "albums", "album", "things", "links",
                    "favorite", "trash", "restore", "archive", "unarchive", "lock", "unlock",
                    "create-album", "share", "download", "delete-forever"
                ],
                "write_gate": "set GPHOTOS_AGENT_WRITE=1 or pass --allow-write",
                "note": "read commands are always safe; write commands mutate your Google Photos account",
            }
        }));
        return Some(0);
    }

    let s = match capture_session() {
        Some(s) => s,
        None => return Some(no_session(command)),
    };
    let mut code = dispatch(&s, command, argv);
    if code == RPC_FAIL {
        // A refused RPC is almost always a stale cached token: revalidation got
        // an empty page and kept it. Drop the cache and retry once with a fresh
        // full capture — this is the exact recovery that fixes the dead list.
        if let Some(fresh) = forced_capture_session() {
            code = dispatch(&fresh, command, argv);
        }
    }
    if code == RPC_FAIL {
        Some(err(command, "Google Photos did not answer — retry"))
    } else {
        Some(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_keys_splits_comma_list() {
        let argv: Vec<String> = ["--agent", "favorite", "--keys", " k1, k2 ,,", "--allow-write"]
            .iter().map(|s| s.to_string()).collect();
        assert_eq!(keys(&argv), vec!["k1", "k2"]);
        assert!(write_allowed(&argv));
    }

    #[test]
    fn delete_forever_confirm_requires_exact_key() {
        let argv: Vec<String> = ["--agent", "delete-forever", "--keys", "K1", "--confirm", "K1"]
            .iter().map(|s| s.to_string()).collect();
        let k = keys(&argv);
        assert_eq!(k.len(), 1);
        assert_eq!(arg(&argv, "--confirm").as_deref(), Some(k[0].as_str()));
        let bad: Vec<String> = ["--agent", "delete-forever", "--keys", "K1", "--confirm", "other"]
            .iter().map(|s| s.to_string()).collect();
        assert_ne!(arg(&bad, "--confirm").as_deref(), Some(keys(&bad)[0].as_str()));
    }

    #[test]
    fn write_gate_defaults_to_off() {
        let argv: Vec<String> = ["--agent", "trash", "--keys", "K1"]
            .iter().map(|s| s.to_string()).collect();
        if std::env::var("GPHOTOS_AGENT_WRITE").is_err() {
            assert!(!write_allowed(&argv));
        }
    }

    #[test]
    fn rpc_fail_is_a_distinct_retry_sentinel() {
        assert_eq!(rpc_fail(), RPC_FAIL);
        assert_ne!(RPC_FAIL, ok("x", json!({})));
        assert_ne!(RPC_FAIL, err("x", "nope"));
    }
}
