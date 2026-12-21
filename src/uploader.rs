// Native Rust replacement for the external gotohp uploader (branch slice).
// Protocol constants ported from xob0t/gotohp (see docs/NATIVE-UPLOADER.md).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const EXCHANGE_URL: &str = "https://android.clients.google.com/auth";
const REFRESH_URL: &str = "https://android.googleapis.com/auth";
const UPLOAD_URL: &str = "https://photos.googleapis.com/data/upload/uploadmedia/interactive";
const HASHCHECK_URL: &str =
    "https://photosdata-pa.googleapis.com/6439526531001121323/5084965799730810217";
const COMMIT_URL: &str =
    "https://photosdata-pa.googleapis.com/6439526531001121323/16538846908252377752";
const PHOTOS_CERT: &str = "24bb24c05e47e0aefa68a58a766179d9b613a600";
const PLAY_CERT: &str = "38918a453d07199354f8b19af05ec6562ced5788";
const PHOTOS_SERVICE: &str = "oauth2:openid https://www.googleapis.com/auth/mobileapps.native https://www.googleapis.com/auth/photos.native";

// ---------- SHA-1 (streaming, no extra dependency) ----------

struct Sha1 {
    h: [u32; 5],
    buf: [u8; 64],
    buf_len: usize,
    total: u64,
}

impl Sha1 {
    fn new() -> Self {
        Sha1 {
            h: [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0],
            buf: [0; 64],
            buf_len: 0,
            total: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total = self.total.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (self.h[0], self.h[1], self.h[2], self.h[3], self.h[4]);
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let tmp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        self.h[0] = self.h[0].wrapping_add(a);
        self.h[1] = self.h[1].wrapping_add(b);
        self.h[2] = self.h[2].wrapping_add(c);
        self.h[3] = self.h[3].wrapping_add(d);
        self.h[4] = self.h[4].wrapping_add(e);
    }

    fn finalize(mut self) -> [u8; 20] {
        let bit_len = self.total.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buf_len != 56 {
            self.update(&[0]);
        }
        // append length without counting it in total via update()
        let mut len_block = [0u8; 8];
        len_block.copy_from_slice(&bit_len.to_be_bytes());
        // buf_len is 56 here; fill the rest directly
        self.buf[56..64].copy_from_slice(&len_block);
        let block = self.buf;
        self.compress(&block);
        let mut out = [0u8; 20];
        for (i, v) in self.h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
        }
        out
    }
}

pub fn sha1_digest(data: &[u8]) -> [u8; 20] {
    let mut s = Sha1::new();
    s.update(data);
    s.finalize()
}

pub fn sha1_file(path: &Path) -> std::io::Result<[u8; 20]> {
    let mut f = std::fs::File::open(path)?;
    let mut s = Sha1::new();
    let mut buf = [0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        s.update(&buf[..n]);
    }
    Ok(s.finalize())
}

// ---------- base64 (encode only) ----------

pub fn b64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

// ---------- minimal protobuf ----------

#[derive(Debug, Clone, PartialEq)]
enum PbVal {
    Var(u64),
    Bytes(Vec<u8>),
}

fn pb_varint(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    out
}

fn pb_tag(field: u32, wire: u32) -> Vec<u8> {
    pb_varint(((field as u64) << 3) | wire as u64)
}

fn pb_varint_field(field: u32, v: u64) -> Vec<u8> {
    let mut out = pb_tag(field, 0);
    out.extend(pb_varint(v));
    out
}

fn pb_bytes_field(field: u32, b: &[u8]) -> Vec<u8> {
    let mut out = pb_tag(field, 2);
    out.extend(pb_varint(b.len() as u64));
    out.extend_from_slice(b);
    out
}

fn pb_read_varint(body: &[u8], pos: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    let mut shift = 0;
    while *pos < body.len() && shift < 70 {
        let byte = body[*pos];
        *pos += 1;
        v |= ((byte & 0x7f) as u64) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
        shift += 7;
    }
    None
}

fn pb_fields(body: &[u8]) -> Vec<(u32, PbVal)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < body.len() {
        let Some(tag) = pb_read_varint(body, &mut pos) else { break };
        let field = (tag >> 3) as u32;
        match tag & 7 {
            0 => {
                let Some(v) = pb_read_varint(body, &mut pos) else { break };
                out.push((field, PbVal::Var(v)));
            }
            2 => {
                let Some(len) = pb_read_varint(body, &mut pos) else { break };
                let len = len as usize;
                if pos + len > body.len() {
                    break;
                }
                out.push((field, PbVal::Bytes(body[pos..pos + len].to_vec())));
                pos += len;
            }
            5 => {
                if pos + 4 > body.len() { break; }
                pos += 4;
            }
            1 => {
                if pos + 8 > body.len() { break; }
                pos += 8;
            }
            _ => break,
        }
    }
    out
}

fn pb_first<'a>(fields: &'a [(u32, PbVal)], want: u32) -> Option<&'a PbVal> {
    fields.iter().find(|(f, _)| *f == want).map(|(_, v)| v)
}

fn pb_bytes_of(fields: &[(u32, PbVal)], want: u32) -> Option<&[u8]> {
    match pb_first(fields, want) {
        Some(PbVal::Bytes(b)) => Some(b),
        _ => None,
    }
}

fn pb_string_of(fields: &[(u32, PbVal)], want: u32) -> String {
    pb_bytes_of(fields, want)
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default()
}

pub fn build_get_upload_token(size: u64) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(pb_varint_field(1, 2));
    out.extend(pb_varint_field(2, 2));
    out.extend(pb_varint_field(3, 1));
    out.extend(pb_varint_field(4, 3));
    out.extend(pb_varint_field(7, size));
    out
}

pub fn build_hash_check(sha1: &[u8; 20]) -> Vec<u8> {
    let inner_hash = pb_bytes_field(1, sha1);
    let mut level2 = pb_bytes_field(1, &inner_hash);
    level2.extend(pb_bytes_field(2, &[]));
    pb_bytes_field(1, &level2)
}

pub fn parse_scotty_token(body: &[u8]) -> Result<(i64, Vec<u8>), String> {
    let fields = pb_fields(body);
    let mut f1: Option<u64> = None;
    let mut f2: Option<Vec<u8>> = None;
    for (n, v) in &fields {
        match (n, v) {
            (1, PbVal::Var(x)) if f1.is_none() => f1 = Some(*x),
            (2, PbVal::Bytes(b)) if f2.is_none() => f2 = Some(b.clone()),
            _ => {}
        }
    }
    match (f1, f2) {
        (Some(2), Some(b)) if !b.is_empty() => Ok((2, b)),
        _ => Err("bad scotty finalize envelope".into()),
    }
}

pub fn build_commit_upload(
    token_f1: i64,
    token_f2: &[u8],
    file_name: &str,
    sha1: &[u8; 20],
    timestamp: i64,
    quality: i64,
    model: &str,
) -> Vec<u8> {
    let mut token = pb_varint_field(1, token_f1 as u64);
    token.extend(pb_bytes_field(2, token_f2));
    let mut ts = pb_varint_field(1, timestamp as u64);
    ts.extend(pb_varint_field(2, 46000000));
    let mut inner = pb_bytes_field(1, &token);
    inner.extend(pb_bytes_field(2, file_name.as_bytes()));
    inner.extend(pb_bytes_field(3, sha1));
    inner.extend(pb_bytes_field(4, &ts));
    inner.extend(pb_varint_field(7, quality as u64));
    inner.extend(pb_varint_field(10, 1));
    let mut device = pb_bytes_field(3, model.as_bytes());
    device.extend(pb_bytes_field(4, b"Google"));
    device.extend(pb_varint_field(5, 28));
    let mut out = pb_bytes_field(1, &inner);
    out.extend(pb_bytes_field(2, &device));
    out.extend(pb_bytes_field(3, &[1, 3]));
    out
}

pub fn parse_remote_media_key(body: &[u8]) -> String {
    let top = pb_fields(body);
    let Some(bytes) = pb_bytes_of(&top, 1) else { return String::new() };
    let level1 = pb_fields(bytes);
    if let Some(b2) = pb_bytes_of(&level1, 2) {
        let level2 = pb_fields(b2);
        if let Some(b3) = pb_bytes_of(&level2, 2) {
            let key = pb_string_of(&pb_fields(b3), 1);
            if !key.is_empty() {
                return key;
            }
        }
        if let Some(b6) = pb_bytes_of(&level2, 6) {
            let key = pb_string_of(&pb_fields(b6), 1);
            if !key.is_empty() {
                return key;
            }
        }
    }
    String::new()
}

pub fn parse_create_media_key(body: &[u8]) -> String {
    for (n, v) in pb_fields(body) {
        if n != 1 {
            continue;
        }
        if let PbVal::Bytes(item) = v {
            let item_fields = pb_fields(&item);
            if let Some(result) = pb_bytes_of(&item_fields, 3) {
                let key = pb_string_of(&pb_fields(result), 1);
                if !key.is_empty() {
                    return key;
                }
            }
        }
    }
    String::new()
}

// ---------- form encoding (application/x-www-form-urlencoded) ----------

pub fn form_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn form_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_form_pairs(raw: &str) -> Vec<(String, String)> {
    raw.split('&')
        .filter(|p| !p.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (form_decode(k), form_decode(v))
        })
        .collect()
}

fn build_form(pairs: &[(String, String)]) -> String {
    let mut sorted: Vec<(String, String)> = pairs.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    sorted
        .iter()
        .map(|(k, v)| format!("{}={}", form_encode(k), form_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn parse_kv_response(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

fn kv_get<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

// ---------- credential ----------

#[derive(Clone, Debug)]
pub struct Credential {
    pub android_id: String,
    pub email: String,
    pub master_token: String,
    pub lang: String,
    pub raw: String,
}

pub fn normalize_oauth_token(s: &str) -> Result<String, String> {
    let trimmed = s.trim();
    let value = trimmed.strip_prefix("oauth_token=").unwrap_or(trimmed).trim();
    if value.len() < 16 || value.len() > 8192 || value.chars().any(|c| c == '\r' || c == '\n') {
        return Err("oauth_token looks invalid (too short, too long, or has newlines)".into());
    }
    Ok(value.to_string())
}

pub fn build_exchange_body(token: &str, android_id: &str) -> String {
    let pairs: Vec<(String, String)> = [
        ("ACCESS_TOKEN", "1"),
        ("Email", "oauth-token@example.com"),
        ("Token", token),
        ("accountType", "HOSTED_OR_GOOGLE"),
        ("add_account", "1"),
        ("androidId", android_id),
        ("callerSig", PLAY_CERT),
        ("client_sig", PLAY_CERT),
        ("device_country", "us"),
        ("droidguard_results", "dummy123"),
        ("google_play_services_version", "240913000"),
        ("has_permission", "1"),
        ("lang", "en"),
        ("operatorCountry", "us"),
        ("sdk_version", "17"),
        ("service", "ac2dm"),
        ("source", "android"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    build_form(&pairs)
}

pub fn build_credential(android_id: &str, email: &str, master_token: &str) -> String {
    let pairs: Vec<(String, String)> = [
        ("androidId", android_id),
        ("app", "com.google.android.apps.photos"),
        ("callerPkg", "com.google.android.apps.photos"),
        ("callerSig", PHOTOS_CERT),
        ("client_sig", PHOTOS_CERT),
        ("device_country", "us"),
        ("Email", email),
        ("google_play_services_version", "240913000"),
        ("lang", "en_US"),
        ("oauth2_foreground", "1"),
        ("operatorCountry", "us"),
        ("sdk_version", "33"),
        ("service", PHOTOS_SERVICE),
        ("source", "android"),
        ("Token", master_token),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    build_form(&pairs)
}

pub fn parse_credential(raw: &str) -> Credential {
    let pairs = parse_form_pairs(raw);
    let get = |k: &str| kv_get(&pairs, k).unwrap_or("").to_string();
    let lang = get("lang");
    Credential {
        android_id: get("androidId"),
        email: get("Email"),
        master_token: get("Token"),
        lang: if lang.is_empty() { "en_US".into() } else { lang },
        raw: raw.to_string(),
    }
}

pub fn refresh_body(raw: &str) -> String {
    let mut pairs: Vec<(String, String)> = parse_form_pairs(raw)
        .into_iter()
        .filter(|(k, _)| {
            !matches!(
                k.as_str(),
                "it_caveat_types" | "assertion_jwt" | "token_binding_alias"
            )
        })
        .collect();
    let force = |pairs: &mut Vec<(String, String)>, key: &str| {
        if let Some(slot) = pairs.iter_mut().find(|(k, _)| k == key) {
            slot.1 = "com.google.android.apps.photos".to_string();
        } else {
            pairs.push((key.to_string(), "com.google.android.apps.photos".to_string()));
        }
    };
    force(&mut pairs, "app");
    force(&mut pairs, "callerPkg");
    build_form(&pairs)
}

pub fn parse_bearer(text: &str) -> Result<(String, i64), String> {
    let pairs = parse_kv_response(text);
    if let Some(e) = kv_get(&pairs, "Error") {
        return Err(match e {
            "BadAuthentication" => {
                "upload credential rejected — sign in for uploads again".into()
            }
            "ChallengeRequired" => {
                "Google challenged this sign-in — re-capture your upload login".into()
            }
            other => format!("auth rejected: {other}"),
        });
    }
    if kv_get(&pairs, "TokenEncrypted") == Some("1") {
        return Err(
            "Google returned an encrypted auth token (TokenEncrypted) — this credential \
             needs token-binding, which is not ported yet; sign in again or use gotohp"
                .into(),
        );
    }
    let auth = kv_get(&pairs, "Auth")
        .filter(|v| !v.is_empty())
        .ok_or("auth response missing Auth")?;
    let expiry: i64 = kv_get(&pairs, "Expiry")
        .and_then(|v| v.parse().ok())
        .ok_or("auth response missing Expiry")?;
    Ok((auth.to_string(), expiry))
}

pub fn generate_android_id() -> String {
    let mut buf = [0u8; 8];
    let read_ok = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .is_ok();
    if !read_ok {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0)
            ^ ((std::process::id() as u64) << 32);
        buf.copy_from_slice(&nanos.to_be_bytes());
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

fn auth_error_message(code: &str) -> String {
    match code {
        "BadAuthentication" => "Google rejected this sign-in token — capture a fresh one".into(),
        "NeedsBrowser" => "Google wants a fresh browser sign-in for uploads".into(),
        "MissingDroidguard" => "device verification was rejected by Google".into(),
        other => format!("Google auth failed: {other}"),
    }
}

pub fn exchange_oauth_token(token: &str) -> Result<Credential, String> {
    let token = normalize_oauth_token(token)?;
    let android_id = generate_android_id();
    let body = build_exchange_body(&token, &android_id);
    let text = crate::library::http_post_form(
        EXCHANGE_URL,
        &body,
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Accept-Encoding", "identity"),
            ("User-Agent", "GoogleAuth/1.4"),
        ],
    )
    .ok_or("could not reach Google to exchange the sign-in token")?;
    let pairs = parse_kv_response(&text);
    if let Some(e) = kv_get(&pairs, "Error") {
        return Err(auth_error_message(e));
    }
    let master = kv_get(&pairs, "Token")
        .filter(|v| !v.is_empty())
        .ok_or("Google did not return a credential token")?;
    let email = kv_get(&pairs, "Email")
        .filter(|v| v.contains('@') && !v.chars().any(|c| c.is_whitespace()))
        .ok_or("Google did not return a valid account email")?;
    let raw = build_credential(&android_id, email, master);
    Ok(parse_credential(&raw))
}

pub fn refresh_bearer(cred: &Credential) -> Result<(String, i64), String> {
    if cred.raw.contains("token_binding_alias") {
        return Err(
            "this credential uses token-binding (ADB-imported), which is not ported              yet — sign in for uploads again to get a fresh credential"
                .into(),
        );
    }
    let body = refresh_body(&cred.raw);
    let ua = "GoogleAuth/1.4 (Pixel XL PQ2A.190205.001); gzip";
    let text = crate::library::http_post_form(
        REFRESH_URL,
        &body,
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Accept-Encoding", "gzip"),
            ("app", "com.google.android.apps.photos"),
            ("device", &cred.android_id),
            ("User-Agent", ua),
        ],
    )
    .ok_or("could not reach Google auth to refresh the upload token")?;
    parse_bearer(&text)
}

// ---------- credential store (JSON, with legacy gotohp.config migration) ----------

pub fn store_path() -> PathBuf {
    crate::config_dir().join("upload-creds.json")
}

fn parse_gotohp_yaml(text: &str) -> (Vec<Credential>, Option<String>) {
    let mut creds = Vec::new();
    let mut selected = None;
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("- ") {
            let raw = rest.trim().trim_matches('"');
            if raw.contains('=') {
                creds.push(parse_credential(raw));
            }
        } else if let Some(rest) = t.strip_prefix("selected:") {
            let v = rest.trim().trim_matches('"');
            if !v.is_empty() {
                selected = Some(form_decode(v));
            }
        }
    }
    (creds, selected)
}

pub fn load_store_at(path: &Path) -> (Vec<Credential>, Option<String>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (vec![], None);
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        // Tolerate a legacy YAML store pasted at this path.
        return parse_gotohp_yaml(&text);
    };
    let creds = v
        .get("credentials")
        .and_then(|c| c.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str())
                .map(parse_credential)
                .collect()
        })
        .unwrap_or_default();
    let selected = v
        .get("selected")
        .and_then(|x| x.as_str())
        .map(|x| x.to_string())
        .filter(|x| !x.is_empty());
    (creds, selected)
}

pub fn load_store() -> (Vec<Credential>, Option<String>) {
    let path = store_path();
    let (creds, selected) = load_store_at(&path);
    if !creds.is_empty() {
        return (creds, selected);
    }
    // Lazy copy-only migration from a legacy gotohp.config (never modified:
    // the external watcher may still read it).
    let mut candidates: Vec<PathBuf> = vec![
        crate::app_root().join("gotohp.config"),
    ];
    if let Some(c) = dirs::config_dir() {
        candidates.push(c.join("gotohp").join("gotohp.config"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("gotohp.config"));
        }
    }
    for cand in candidates {
        if let Ok(text) = std::fs::read_to_string(&cand) {
            let (migrated, sel) = parse_gotohp_yaml(&text);
            if !migrated.is_empty() {
                let sel = sel.unwrap_or_else(|| migrated[0].email.clone());
                let _ = save_store_at(&path, &migrated, &sel);
                return (migrated, Some(sel));
            }
        }
    }
    (creds, selected)
}

pub fn save_store_at(path: &Path, creds: &[Credential], selected: &str) -> bool {
    let value = serde_json::json!({
        "credentials": creds.iter().map(|c| c.raw.as_str()).collect::<Vec<_>>(),
        "selected": selected,
    });
    crate::library::write_secret(path, &value.to_string())
}

pub fn upsert_store_at(path: &Path, new_cred: Credential) -> bool {
    let (mut creds, _) = load_store_at(path);
    creds.retain(|c| !c.email.eq_ignore_ascii_case(&new_cred.email));
    let email = new_cred.email.clone();
    creds.push(new_cred);
    save_store_at(path, &creds, &email)
}

pub fn find_credential<'a>(creds: &'a [Credential], account: &str, selected: &Option<String>) -> Option<&'a Credential> {
    if !account.is_empty() {
        return creds.iter().rev().find(|c| c.email.eq_ignore_ascii_case(account));
    }
    let sel = selected.as_deref().unwrap_or("");
    creds
        .iter()
        .rev()
        .find(|c| !sel.is_empty() && c.email.eq_ignore_ascii_case(sel))
}

// ---------- HTTP via curl (config on stdin, temp header/body files) ----------

struct HttpResp {
    status: u32,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

enum ReqBody {
    Bytes(Vec<u8>),
    File(PathBuf),
}

fn temp_path(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("gphotos-up-{tag}-{}-{nanos}", std::process::id()))
}

fn curl_req(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<ReqBody>,
    timeout_secs: u32,
) -> Option<HttpResp> {
    let hdr_path = temp_path("hdr");
    let mut body_temp: Option<PathBuf> = None;
    let mut cfg = format!("url = {}\n", crate::library::curl_quote(url));
    for (k, v) in headers {
        cfg.push_str(&format!(
            "header = {}\n",
            crate::library::curl_quote(&format!("{k}: {v}"))
        ));
    }
    if method != "GET" {
        cfg.push_str(&format!("request = {}\n", crate::library::curl_quote(method)));
    }
    match &body {
        Some(ReqBody::Bytes(bytes)) => {
            let p = temp_path("body");
            #[cfg(unix)]
            {
                use std::io::Write;
                use std::os::unix::fs::OpenOptionsExt;
                let mut opts = std::fs::OpenOptions::new();
                opts.write(true).create_new(true);
                opts.mode(0o600);
                if opts.open(&p).and_then(|mut f| f.write_all(bytes)).is_err() {
                    return None;
                }
            }
            #[cfg(not(unix))]
            {
                std::fs::write(&p, bytes).ok()?;
            }
            cfg.push_str(&format!(
                "data-binary = {}\n",
                crate::library::curl_quote(&format!("@{}", p.to_string_lossy()))
            ));
            body_temp = Some(p);
        }
        Some(ReqBody::File(p)) => {
            cfg.push_str(&format!(
                "data-binary = {}\n",
                crate::library::curl_quote(&format!("@{}", p.to_string_lossy()))
            ));
        }
        None => {}
    }
    let mut cmd = std::process::Command::new("curl");
    cmd.arg("-s").arg("--compressed");
    if timeout_secs > 0 {
        cmd.arg("--max-time").arg(timeout_secs.to_string());
    }
    cmd.arg("-D")
        .arg(hdr_path.to_string_lossy().as_ref())
        .arg("-K")
        .arg("-")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().ok()?;
    if let Some(mut inp) = child.stdin.take() {
        use std::io::Write;
        let _ = inp.write_all(cfg.as_bytes());
    }
    let out = child.wait_with_output().ok();
    if let Some(p) = &body_temp {
        let _ = std::fs::remove_file(p);
    }
    let out = out?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&hdr_path);
        return None;
    }
    let hdr_text = std::fs::read_to_string(&hdr_path).unwrap_or_default();
    let _ = std::fs::remove_file(&hdr_path);
    let mut status = 0u32;
    let mut headers_out = Vec::new();
    for line in hdr_text.lines() {
        if let Some(rest) = line.strip_prefix("HTTP/") {
            status = rest
                .split_whitespace()
                .nth(1)
                .and_then(|c| c.parse().ok())
                .unwrap_or(0);
        } else if let Some((k, v)) = line.split_once(':') {
            headers_out.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    Some(HttpResp {
        status,
        headers: headers_out,
        body: out.stdout,
    })
}

fn header_get<'a>(resp: &'a HttpResp, name: &str) -> Option<&'a str> {
    resp.headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn sleep_backoff(attempt: u32) {
    let secs = (1u64 << attempt.min(5)).min(30);
    std::thread::sleep(Duration::from_secs(secs));
}

fn retry_sleep(resp: &HttpResp, attempt: u32) {
    let floor = (1u64 << attempt.min(5)).min(30);
    let ra = header_get(resp, "retry-after")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(0)
        .min(300);
    std::thread::sleep(Duration::from_secs(floor.max(ra)));
}

fn photos_headers(auth: &str, lang: &str, extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut h = vec![
        ("Authorization".into(), format!("Bearer {auth}")),
        (
            "User-Agent".into(),
            format!(
                "com.google.android.apps.photos/49029607 (Linux; U; Android 9; {lang}; Pixel XL; Build/PQ2A.190205.001; Cronet/127.0.6510.5) (gzip)"
            ),
        ),
        ("Accept-Encoding".into(), "gzip".into()),
        ("Accept-Language".into(), lang.to_string()),
    ];
    for (k, v) in extra {
        h.push((k.to_string(), v.to_string()));
    }
    h
}

fn ensure_bearer(
    cred: &Credential,
    cache: &mut Option<(String, i64)>,
) -> Result<String, String> {
    if let Some((auth, expiry)) = cache {
        if *expiry > now_secs() {
            return Ok(auth.clone());
        }
    }
    let (auth, expiry) = refresh_bearer(cred)?;
    *cache = Some((auth.clone(), expiry));
    Ok(auth)
}

fn upload_one(
    cred: &Credential,
    cache: &mut Option<(String, i64)>,
    path: &Path,
    quality: i64,
    model: &str,
) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot read file: {e}"))?;
    let size = meta.len();
    let mut timestamp = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    if timestamp <= 0 {
        timestamp = now_secs();
    }
    let sha1 = sha1_file(path).map_err(|e| format!("cannot hash file: {e}"))?;
    let lang = if cred.lang.is_empty() { "en_US".to_string() } else { cred.lang.clone() };

    // Dedup check (non-fatal on error, like gotohp).
    {
        let auth = ensure_bearer(cred, cache)?;
        let headers = photos_headers(&auth, &lang, &[("Content-Type", "application/x-protobuf")]);
        if let Some(resp) = curl_req(
            "POST",
            HASHCHECK_URL,
            &headers,
            Some(ReqBody::Bytes(build_hash_check(&sha1))),
            30,
        ) {
            if (200..300).contains(&resp.status) {
                let key = parse_remote_media_key(&resp.body);
                if !key.is_empty() {
                    return Ok(key);
                }
            }
        }
    }

    // Session initiation -> upload id header.
    let upload_id = {
        let auth = ensure_bearer(cred, cache)?;
        let hash_header = format!("sha1={}", b64_encode(&sha1));
        let headers = photos_headers(
            &auth,
            &lang,
            &[
                ("Content-Type", "application/x-protobuf"),
                ("X-Goog-Hash", &hash_header),
                ("X-Upload-Content-Length", &size.to_string()),
            ],
        );
        let resp = curl_req(
            "POST",
            UPLOAD_URL,
            &headers,
            Some(ReqBody::Bytes(build_get_upload_token(size))),
            30,
        )
        .ok_or("could not start upload session (network)")?;
        if !(200..300).contains(&resp.status) {
            return Err(format!("could not start upload session (HTTP {})", resp.status));
        }
        header_get(&resp, "x-guploader-uploadid")
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty())
            .ok_or("upload session response missing upload id")?
    };

    // Whole-file PUT, retrying from byte 0 with the same upload id.
    let put_url = format!("{UPLOAD_URL}?upload_id={upload_id}");
    let (token_f1, token_f2) = {
        let mut last_err = String::new();
        let mut parsed = None;
        for attempt in 0..4u32 {
            let auth = ensure_bearer(cred, cache)?;
            let headers = photos_headers(
                &auth,
                &lang,
                &[("Content-Type", "")],
            );
            match curl_req("PUT", &put_url, &headers, Some(ReqBody::File(path.to_path_buf())), 0) {
                Some(resp) if (200..300).contains(&resp.status) => {
                    if std::env::var("GPHOTOS_UPLOADER_DEBUG").is_ok() {
                        eprintln!("[native-upload] PUT {} body={}", resp.status, String::from_utf8_lossy(&resp.body).chars().take(300).collect::<String>());
                    }
                    match parse_scotty_token(&resp.body) {
                        Ok(pair) => { parsed = Some(pair); break; }
                        Err(e) => last_err = e,
                    }
                }
                Some(resp) => {
                    if std::env::var("GPHOTOS_UPLOADER_DEBUG").is_ok() {
                        eprintln!("[native-upload] PUT {} body={}", resp.status, String::from_utf8_lossy(&resp.body).chars().take(500).collect::<String>());
                    }
                    last_err = format!("upload PUT failed (HTTP {})", resp.status)
                }
                None => last_err = "upload PUT failed (network)".into(),
            }
            if attempt < 3 {
                sleep_backoff(attempt);
            }
        }
        parsed.ok_or(last_err)?
    };

    // Commit (retry only transport / 429 / 5xx; 2xx without a key is fatal).
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let commit_body = build_commit_upload(token_f1, &token_f2, &file_name, &sha1, timestamp, quality, model);
    let mut last_err = String::new();
    for attempt in 0..4u32 {
        let auth = ensure_bearer(cred, cache)?;
        let headers = photos_headers(
            &auth,
            &lang,
            &[
                ("Content-Type", "application/x-protobuf"),
                ("x-goog-ext-173412678-bin", "CgcIAhClARgC"),
                ("x-goog-ext-174067345-bin", "CgIIAg=="),
            ],
        );
        match curl_req("POST", COMMIT_URL, &headers, Some(ReqBody::Bytes(commit_body.clone())), 30) {
            Some(resp) if (200..300).contains(&resp.status) => {
                let key = parse_create_media_key(&resp.body);
                if key.is_empty() {
                    return Err("commit succeeded without a media key".into());
                }
                verify_committed(cred, cache, &sha1, &key)?;
                return Ok(key);
            }
            Some(resp) if resp.status == 429 || resp.status >= 500 => {
                last_err = format!("commit failed (HTTP {})", resp.status);
                if attempt < 3 {
                    retry_sleep(&resp, attempt);
                    continue;
                }
            }
            Some(resp) => return Err(format!("commit failed (HTTP {})", resp.status)),
            None => last_err = "commit failed (network)".into(),
        }
        if attempt < 3 {
            sleep_backoff(attempt);
        }
    }
    Err(last_err)
}


// Global RPC pacing: Google caps commit-phase RPCs at 480/min/user
// (gotohp #114). Stay well under it; sequential uploads rarely approach
// this, but large batches must flatten instead of erroring out.
pub const MAX_RPC_PER_MIN: usize = 400;

pub struct RateLimiter {
    stamps: std::collections::VecDeque<std::time::Instant>,
}

fn rpc_would_block(count: usize, cost: usize) -> bool {
    count + cost > MAX_RPC_PER_MIN
}

impl RateLimiter {
    pub fn new() -> Self {
        RateLimiter { stamps: Default::default() }
    }

    pub fn acquire(&mut self, cost: usize) {
        loop {
            let cutoff = std::time::Instant::now() - Duration::from_secs(60);
            while self.stamps.front().map(|t| *t <= cutoff).unwrap_or(false) {
                self.stamps.pop_front();
            }
            if !rpc_would_block(self.stamps.len(), cost) {
                let now = std::time::Instant::now();
                for _ in 0..cost.max(1) {
                    self.stamps.push_back(now);
                }
                return;
            }
            let wait = self
                .stamps
                .front()
                .map(|t| (*t + Duration::from_secs(60)).saturating_duration_since(std::time::Instant::now()))
                .unwrap_or(Duration::from_secs(1));
            std::thread::sleep(wait.max(Duration::from_millis(100)));
        }
    }
}


pub fn hash_check_key(
    cred: &Credential,
    cache: &mut Option<(String, i64)>,
    sha1: &[u8; 20],
) -> Result<String, String> {
    let lang = if cred.lang.is_empty() { "en_US" } else { &cred.lang };
    let auth = ensure_bearer(cred, cache)?;
    let headers = photos_headers(&auth, lang, &[("Content-Type", "application/x-protobuf")]);
    let resp = curl_req(
        "POST",
        HASHCHECK_URL,
        &headers,
        Some(ReqBody::Bytes(build_hash_check(sha1))),
        30,
    )
    .ok_or("hash check failed (network)")?;
    if !(200..300).contains(&resp.status) {
        return Err(format!("hash check failed (HTTP {})", resp.status));
    }
    Ok(parse_remote_media_key(&resp.body))
}

fn verify_committed(
    cred: &Credential,
    cache: &mut Option<(String, i64)>,
    sha1: &[u8; 20],
    committed_key: &str,
) -> Result<(), String> {
    // A different key for the same hash means something is inconsistent;
    // an empty answer right after commit is likely server lag, so the
    // commit's own mediaKey wins after a few retries.
    for attempt in 0..3 {
        match hash_check_key(cred, cache, sha1) {
            Ok(k) if k == committed_key => return Ok(()),
            Ok(k) if !k.is_empty() => {
                return Err(format!(
                    "commit verification mismatch: committed {committed_key}, hash-check found {k}"
                ))
            }
            _ => {
                if attempt < 2 {
                    std::thread::sleep(Duration::from_secs(2));
                }
            }
        }
    }
    Ok(())
}

// ---------- albums (gotohp-compatible) ----------

const CREATE_ALBUM_URL: &str =
    "https://photosdata-pa.googleapis.com/6439526531001121323/8386163679468898444";
const ADD_ALBUM_URL: &str =
    "https://photosdata-pa.googleapis.com/6439526531001121323/484917746253879292";

fn device_info(model: &str) -> Vec<u8> {
    let mut d = pb_bytes_field(3, model.as_bytes());
    d.extend(pb_bytes_field(4, b"Google"));
    d.extend(pb_varint_field(5, 28));
    d
}

pub fn build_create_album(name: &str, timestamp: i64, media_keys: &[String], model: &str) -> Vec<u8> {
    let mut out = pb_bytes_field(1, name.as_bytes());
    out.extend(pb_varint_field(2, timestamp as u64));
    out.extend(pb_varint_field(3, 1));
    for key in media_keys {
        let inner = pb_bytes_field(1, key.as_bytes());
        out.extend(pb_bytes_field(4, &pb_bytes_field(1, &inner)));
    }
    out.extend(pb_bytes_field(6, &[]));
    out.extend(pb_bytes_field(7, &pb_varint_field(1, 3)));
    out.extend(pb_bytes_field(8, &device_info(model)));
    out
}

pub fn parse_create_album_key(body: &[u8]) -> String {
    let top = pb_fields(body);
    match pb_bytes_of(&top, 1) {
        Some(b) => pb_string_of(&pb_fields(b), 1),
        None => String::new(),
    }
}

pub fn build_add_to_album(media_keys: &[String], album_key: &str, timestamp: i64, model: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for key in media_keys {
        out.extend(pb_bytes_field(1, key.as_bytes()));
    }
    out.extend(pb_bytes_field(2, album_key.as_bytes()));
    out.extend(pb_bytes_field(5, &pb_varint_field(1, 2)));
    out.extend(pb_bytes_field(6, &device_info(model)));
    out.extend(pb_varint_field(7, timestamp as u64));
    out
}

fn album_headers(auth: &str, lang: &str) -> Vec<(String, String)> {
    photos_headers(
        auth,
        lang,
        &[
            ("Content-Type", "application/x-protobuf"),
            ("x-goog-ext-173412678-bin", "CgcIAhClARgC"),
            ("x-goog-ext-174067345-bin", "CgIIAg=="),
        ],
    )
}

pub fn create_album(
    cred: &Credential,
    cache: &mut Option<(String, i64)>,
    name: &str,
    media_keys: &[String],
    model: &str,
) -> Result<String, String> {
    let lang = if cred.lang.is_empty() { "en_US" } else { &cred.lang };
    let auth = ensure_bearer(cred, cache)?;
    let headers = album_headers(&auth, lang);
    let body = build_create_album(name, now_secs(), media_keys, model);
    let resp = curl_req("POST", CREATE_ALBUM_URL, &headers, Some(ReqBody::Bytes(body)), 30)
        .ok_or("could not create album (network)")?;
    if !(200..300).contains(&resp.status) {
        return Err(format!("could not create album (HTTP {})", resp.status));
    }
    let key = parse_create_album_key(&resp.body);
    if key.is_empty() {
        return Err("album creation returned no key".into());
    }
    Ok(key)
}

pub fn add_to_album(
    cred: &Credential,
    cache: &mut Option<(String, i64)>,
    album_key: &str,
    media_keys: &[String],
    model: &str,
) -> Result<(), String> {
    let lang = if cred.lang.is_empty() { "en_US" } else { &cred.lang };
    let auth = ensure_bearer(cred, cache)?;
    let headers = album_headers(&auth, lang);
    let body = build_add_to_album(media_keys, album_key, now_secs(), model);
    let resp = curl_req("POST", ADD_ALBUM_URL, &headers, Some(ReqBody::Bytes(body)), 30)
        .ok_or("could not add to album (network)")?;
    if !(200..300).contains(&resp.status) {
        return Err(format!("could not add to album (HTTP {})", resp.status));
    }
    Ok(())
}

pub fn is_album_key(s: &str) -> bool {
    s.len() > 6 && s.starts_with("AF1Qip")
}


// ---------- Live Photo components + blueprint commit ----------

pub const RESULT_ITEM_MASK_B64: &str = "CnsKAggBEAEaAggBIgIIASoQCgIIARICCAEaAggBIgIIATICCAGCAQIIAYoBAggBmgECCAGiAQIIAaoBCggBKgIgATICCAHKAQIIAfIBBggBEgIIAfoBAggBggICCAGKAgQKAggBkgIGCAESAggBogICCAGqAgC6AgDCAgAQASpiCAESKggBEhIIARoGCAESAggBIgQIASIAKAEiBggBEgIQASoGCAESAggBMAE4ARoWCAESDAgBGgIIASICCAEoARoCCAEwASIKCAESBggBEgIIASoOCgQIATABEgYIARICCAE6AggBQgIIAUoKCAESAggBGgISAFoSEgIIARoCCAEiCAgBEgQIARACYgIIAXISEgIIARoCCAEiCAgBEgQIARACeggKAggBIgIIAYoBBAoCCAGSAQQIARABqgECCgA=";

pub fn b64_decode(s: &str) -> Vec<u8> {
    fn val(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = s.bytes().filter(|b| val(*b).is_some()).collect();
    let mut out = Vec::new();
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= val(c).unwrap_or(0) << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    out
}

// Upload one component (token + PUT) and return its RAW Scotty envelope plus
// SHA-1. Used by Live Photo pairing; the envelope is never re-encoded.
pub fn upload_component_raw(
    cred: &Credential,
    cache: &mut Option<(String, i64)>,
    path: &Path,
) -> Result<(Vec<u8>, [u8; 20]), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot read file: {e}"))?;
    let size = meta.len();
    let sha1 = sha1_file(path).map_err(|e| format!("cannot hash file: {e}"))?;
    let lang = if cred.lang.is_empty() { "en_US" } else { &cred.lang };
    let upload_id = {
        let auth = ensure_bearer(cred, cache)?;
        let hash_header = format!("sha1={}", b64_encode(&sha1));
        let headers = photos_headers(
            &auth,
            lang,
            &[
                ("Content-Type", "application/x-protobuf"),
                ("X-Goog-Hash", &hash_header),
                ("X-Upload-Content-Length", &size.to_string()),
            ],
        );
        let resp = curl_req(
            "POST",
            UPLOAD_URL,
            &headers,
            Some(ReqBody::Bytes(build_get_upload_token(size))),
            30,
        )
        .ok_or("could not start upload session (network)")?;
        if !(200..300).contains(&resp.status) {
            return Err(format!("could not start upload session (HTTP {})", resp.status));
        }
        header_get(&resp, "x-guploader-uploadid")
            .map(|v| v.to_string())
            .filter(|v| !v.is_empty())
            .ok_or("upload session response missing upload id")?
    };
    let put_url = format!("{UPLOAD_URL}?upload_id={upload_id}");
    let mut last_err = String::new();
    for attempt in 0..4u32 {
        let auth = ensure_bearer(cred, cache)?;
        let headers = photos_headers(&auth, lang, &[("Content-Type", "")]);
        match curl_req("PUT", &put_url, &headers, Some(ReqBody::File(path.to_path_buf())), 0) {
            Some(resp) if (200..300).contains(&resp.status) => {
                parse_scotty_token(&resp.body)?;
                return Ok((resp.body, sha1));
            }
            Some(resp) => last_err = format!("upload PUT failed (HTTP {})", resp.status),
            None => last_err = "upload PUT failed (network)".into(),
        }
        if attempt < 3 {
            sleep_backoff(attempt);
        }
    }
    Err(last_err)
}

fn upload_timestamp(secs: i64, nanos: u32) -> Vec<u8> {
    let mut out = pb_varint_field(1, secs as u64);
    out.extend(pb_varint_field(2, nanos as u64));
    out
}

fn blueprint_request(
    blueprint: Vec<u8>,
    model: &str,
) -> Vec<u8> {
    let mut out = pb_bytes_field(1, &blueprint);
    out.extend(pb_bytes_field(2, &device_info(model)));
    out.extend(pb_bytes_field(5, &b64_decode(RESULT_ITEM_MASK_B64)));
    out
}

pub fn build_live_photo_create(
    photo_raw: &[u8],
    photo_sha1: &[u8; 20],
    file_name: &str,
    secs: i64,
    nanos: u32,
    storage_policy: i64,
    video_raw: &[u8],
    video_sha1: &[u8; 20],
    model: &str,
) -> Vec<u8> {
    let ts = upload_timestamp(secs, nanos);
    let mut bp = pb_bytes_field(1, photo_raw);
    bp.extend(pb_bytes_field(2, file_name.as_bytes()));
    bp.extend(pb_bytes_field(3, photo_sha1));
    bp.extend(pb_bytes_field(5, &ts));
    bp.extend(pb_bytes_field(6, &ts));
    bp.extend(pb_varint_field(7, storage_policy as u64));
    bp.extend(pb_varint_field(10, 1));
    let mut lp = pb_bytes_field(1, video_raw);
    lp.extend(pb_bytes_field(2, video_sha1));
    bp.extend(pb_bytes_field(24, &lp));
    blueprint_request(bp, model)
}

pub fn build_live_photo_reconcile(
    video_raw: &[u8],
    video_sha1: &[u8; 20],
    video_file_name: &str,
    photo_sha1: &[u8; 20],
    secs: i64,
    nanos: u32,
    storage_policy: i64,
    model: &str,
) -> Vec<u8> {
    let ts = upload_timestamp(secs, nanos);
    let mut bp = pb_bytes_field(1, video_raw);
    bp.extend(pb_bytes_field(2, video_file_name.as_bytes()));
    bp.extend(pb_bytes_field(3, video_sha1));
    bp.extend(pb_bytes_field(5, &ts));
    bp.extend(pb_bytes_field(6, &ts));
    bp.extend(pb_varint_field(7, storage_policy as u64));
    bp.extend(pb_varint_field(10, 1));
    let mut rec = pb_varint_field(2, 1);
    rec.extend(pb_bytes_field(3, photo_sha1));
    bp.extend(pb_bytes_field(9, &rec));
    blueprint_request(bp, model)
}

pub fn commit_blueprint(
    cred: &Credential,
    cache: &mut Option<(String, i64)>,
    body: &[u8],
) -> Result<String, String> {
    let lang = if cred.lang.is_empty() { "en_US" } else { &cred.lang };
    let mut last_err = String::new();
    for attempt in 0..4u32 {
        let auth = ensure_bearer(cred, cache)?;
        let headers = photos_headers(
            &auth,
            lang,
            &[
                ("Content-Type", "application/x-protobuf"),
                ("x-goog-ext-173412678-bin", "CgcIAhClARgC"),
                ("x-goog-ext-174067345-bin", "CgIIAg=="),
            ],
        );
        match curl_req("POST", COMMIT_URL, &headers, Some(ReqBody::Bytes(body.to_vec())), 30) {
            Some(resp) if (200..300).contains(&resp.status) => {
                let key = parse_create_media_key(&resp.body);
                if key.is_empty() {
                    return Err("commit succeeded without a media key".into());
                }
                return Ok(key);
            }
            Some(resp) if resp.status == 429 || resp.status >= 500 => {
                last_err = format!("commit failed (HTTP {})", resp.status);
                if attempt < 3 {
                    retry_sleep(&resp, attempt);
                    continue;
                }
            }
            Some(resp) => return Err(format!("commit failed (HTTP {})", resp.status)),
            None => last_err = "commit failed (network)".into(),
        }
        if attempt < 3 {
            sleep_backoff(attempt);
        }
    }
    Err(last_err)
}


// ---------- local resume state (path+size+sha1 -> mediaKey) ----------

#[derive(Clone, Debug)]
pub struct StateEntry {
    pub path: String,
    pub size: u64,
    pub sha1: String,
    pub media_key: String,
    pub ts: i64,
    pub mtime_ns: u64,
}

pub fn mtime_ns_of(path: &Path) -> u64 {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

pub fn sha1_hex(digest: &[u8; 20]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn state_path() -> PathBuf {
    match std::env::var("PHOTODROP_STATE") {
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ => {
            // Shared with photodrop when its state file already exists, so
            // both apps skip the same files. Legacy gphotos-app/state.json
            // stays the fallback for gphotos-only installs.
            let shared = crate::config_base().join("photodrop").join("state.json");
            if shared.is_file() {
                shared
            } else {
                crate::config_dir().join("state.json")
            }
        }
    }
}

pub fn load_state_at(path: &Path) -> Vec<StateEntry> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return vec![];
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return vec![];
    };
    v.get("entries")
        .and_then(|e| e.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| {
                    Some(StateEntry {
                        path: x.get("path")?.as_str()?.to_string(),
                        size: x.get("size")?.as_u64()?,
                        sha1: x.get("sha1")?.as_str()?.to_string(),
                        media_key: x.get("mediaKey")?.as_str()?.to_string(),
                        ts: x.get("ts").and_then(|t| t.as_i64()).unwrap_or(0),
                        mtime_ns: x.get("mtimeNs").and_then(|t| t.as_u64()).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn record_state_at(path: &Path, entry: &StateEntry) -> bool {
    let mut entries = load_state_at(path);
    entries.retain(|e| e.sha1 != entry.sha1);
    entries.push(entry.clone());
    let value = serde_json::json!({
        "entries": entries.iter().map(|e| serde_json::json!({
            "path": e.path, "size": e.size, "sha1": e.sha1,
            "mediaKey": e.media_key, "ts": e.ts, "mtimeNs": e.mtime_ns,
        })).collect::<Vec<_>>(),
    });
    crate::library::write_secret(path, &value.to_string())
}

// Google Photos server-side size limits (photodrop parity): named reason
// shown before upload instead of a late commit failure.
pub fn oversize_reason(path: &Path) -> Option<&'static str> {
    const PHOTO: &[&str] = &["avif","bmp","gif","heic","heif","ico","jpg","jpeg","png","tif","tiff","webp","cr2","cr3","nef","arw","orf","raf","rw2","pef","sr2","dng"];
    const VIDEO: &[&str] = &["3gp","3g2","asf","avi","divx","m2t","m2ts","m4v","mkv","mmv","mod","mov","mp4","mpg","mpeg","mts","tod","wmv","ts","webm"];
    let size = std::fs::metadata(path).map(|m| m.len()).ok()?;
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    if VIDEO.contains(&ext.as_str()) && size > 10 * 1024 * 1024 * 1024 {
        Some("video exceeds the Google Photos 10 GB limit")
    } else if PHOTO.contains(&ext.as_str()) && size > 200 * 1024 * 1024 {
        Some("photo exceeds the Google Photos 200 MB limit")
    } else {
        None
    }
}

pub fn uploaded_today(entries: &[StateEntry]) -> usize {
    let now = now_secs();
    let day_start = now - now.rem_euclid(86400);
    entries.iter().filter(|e| e.ts >= day_start).count()
}

pub fn state_lookup(entries: &[StateEntry], sha1: &str, size: u64) -> Option<String> {
    entries
        .iter()
        .find(|e| e.sha1 == sha1 && e.size == size)
        .map(|e| e.media_key.clone())
}


pub fn upload_files_native(files: &[PathBuf], mode: &str, account: &str, pause: &std::sync::atomic::AtomicBool, cancel: &std::sync::atomic::AtomicBool, progress: &dyn Fn(usize, usize, &Path, f64)) -> (bool, String) {
    let (creds, selected) = load_store();
    let Some(cred) = find_credential(&creds, account, &selected) else {
        let want = if account.is_empty() { "your selected account".to_string() } else { account.to_string() };
        let summary = serde_json::json!({
            "total": files.len(), "succeeded": 0, "failed": files.len(), "skipped": 0,
            "results": files.iter().map(|f| serde_json::json!({
                "path": f.to_string_lossy(), "success": false,
                "error": format!("No upload login for {want} yet — open Sync robot and press \"Open browser & sign me in automatically\" once for this account"),
            })).collect::<Vec<_>>(),
        });
        return (false, summary.to_string());
    };
    let cred = cred.clone();
    let (quality, model) = match mode {
        "saver" => (1i64, "Pixel 2"),
        "quota" => (3i64, "Pixel 8"),
        _ => (3i64, "Pixel XL"),
    };
    let mut cache: Option<(String, i64)> = None;
    let mut results = Vec::new();
    let mut succeeded = 0usize;
    let mut failed = 0usize;
    let mut limiter = RateLimiter::new();
    // Resume state: files already uploaded in an earlier run are skipped
    // locally (path+size+SHA-1), no network call needed.
    let state_enabled = std::env::var("PHOTODROP_NO_STATE").map(|v| v != "1").unwrap_or(true);
    let state_file = state_path();
    let mut state_entries: Vec<StateEntry> = if state_enabled {
        load_state_at(&state_file)
    } else {
        vec![]
    };
    // Account-safety guard (photodrop parity): PHOTODROP_DAILY_CAP caps
    // new uploads per UTC day, counted from the resume-state timestamps.
    let daily_cap: usize = std::env::var("PHOTODROP_DAILY_CAP")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|n| *n > 0)
        .or_else(|| crate::setting("daily_cap", "0").trim().parse().ok())
        .unwrap_or(0);
    let mut cap_left: usize = usize::MAX;
    if daily_cap > 0 && state_enabled {
        let done_today = uploaded_today(&state_entries);
        if done_today >= daily_cap {
            let summary = serde_json::json!({
                "total": files.len(), "succeeded": 0, "failed": files.len(), "skipped": 0,
                "results": files.iter().map(|f| serde_json::json!({
                    "path": f.to_string_lossy(), "success": false,
                    "error": format!("daily cap reached: {done_today} upload(s) already recorded today (PHOTODROP_DAILY_CAP={daily_cap})"),
                })).collect::<Vec<_>>(),
            });
            return (false, summary.to_string());
        }
        cap_left = daily_cap - done_today;
    }
    let mut skipped = 0usize;
    let mut last_speed = 0.0f64; // MB/s of the last completed upload
    let total_files = files.len();
    for (idx, f) in files.iter().enumerate() {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            failed += 1;
            results.push(serde_json::json!({
                "path": f.to_string_lossy(), "success": false, "error": "cancelled",
            }));
            progress(idx + 1, total_files, f, 0.0);
            continue;
        }
        limiter.acquire(3);
        while pause.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
        }
        let pre_sha = if state_enabled { sha1_file(f).ok() } else { None };
        let state_hit = pre_sha.as_ref().and_then(|sha| {
            let size = std::fs::metadata(f).map(|m| m.len()).unwrap_or(0);
            state_lookup(&state_entries, &sha1_hex(sha), size)
        });
        if let Some(key) = state_hit {
            skipped += 1;
            results.push(serde_json::json!({
                "path": f.to_string_lossy(), "success": false, "skipped": true, "mediaKey": key,
            }));
            progress(idx + 1, total_files, f, 0.0);
            continue;
        }
        if cap_left == 0 {
            failed += 1;
            results.push(serde_json::json!({
                "path": f.to_string_lossy(), "success": false,
                "error": format!("daily cap reached (PHOTODROP_DAILY_CAP={daily_cap}) — remaining files not attempted"),
            }));
            progress(idx + 1, total_files, f, 0.0);
            continue;
        }
        let started = std::time::Instant::now();
        match upload_one(&cred, &mut cache, f, quality, model) {
            Ok(key) => {
                let elapsed = started.elapsed().as_secs_f64();
                let fsize = std::fs::metadata(f).map(|m| m.len()).unwrap_or(0);
                last_speed = if elapsed > 0.05 && fsize > 0 {
                    fsize as f64 / 1_048_576.0 / elapsed
                } else {
                    0.0
                };
                succeeded += 1;
                if cap_left != usize::MAX {
                    cap_left = cap_left.saturating_sub(1);
                }
                if state_enabled {
                    if let Some(sha) = pre_sha {
                        let entry = StateEntry {
                            path: f.to_string_lossy().into_owned(),
                            size: std::fs::metadata(f).map(|m| m.len()).unwrap_or(0),
                            sha1: sha1_hex(&sha),
                            media_key: key.clone(),
                            ts: now_secs(),
                            mtime_ns: mtime_ns_of(f),
                        };
                        record_state_at(&state_file, &entry);
                        state_entries.retain(|e| e.sha1 != entry.sha1);
                        state_entries.push(entry);
                    }
                }
                results.push(serde_json::json!({
                    "path": f.to_string_lossy(), "success": true, "mediaKey": key,
                }));
            }
            Err(e) => {
                last_speed = 0.0;
                failed += 1;
                results.push(serde_json::json!({
                    "path": f.to_string_lossy(), "success": false, "error": e,
                }));
            }
        }
        progress(idx + 1, total_files, f, last_speed);
    }
    let summary = serde_json::json!({
        "total": files.len(), "succeeded": succeeded, "failed": failed, "skipped": skipped,
        "results": results,
    });
    (failed == 0, summary.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_known_vectors() {
        assert_eq!(hex(&sha1_digest(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(&sha1_digest(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn b64_known_vectors() {
        assert_eq!(b64_encode(b""), "");
        assert_eq!(b64_encode(b"f"), "Zg==");
        assert_eq!(b64_encode(b"hello"), "aGVsbG8=");
    }

    #[test]
    fn normalize_token_strips_prefix_and_rejects_junk() {
        assert_eq!(normalize_oauth_token("  oauth_token=abcdefghijklmnop  ").unwrap(), "abcdefghijklmnop");
        assert!(normalize_oauth_token("short").is_err());
        assert!(normalize_oauth_token("abc\r\ndefghijklmnop").is_err());
    }

    #[test]
    fn exchange_body_has_required_fields() {
        let body = build_exchange_body("TOK1234567890abc", "0123456789abcdef");
        for needle in ["Token=TOK1234567890abc", "androidId=0123456789abcdef", "service=ac2dm", "accountType=HOSTED_OR_GOOGLE", "droidguard_results=dummy123"] {
            assert!(body.contains(needle), "missing {needle} in {body}");
        }
    }

    #[test]
    fn credential_build_parse_roundtrip() {
        let raw = build_credential("0123456789abcdef", "me@example.com", "MASTERTOKEN");
        let c = parse_credential(&raw);
        assert_eq!(c.email, "me@example.com");
        assert_eq!(c.android_id, "0123456789abcdef");
        assert_eq!(c.master_token, "MASTERTOKEN");
        assert!(raw.contains("service=oauth2%3Aopenid+https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fphotos.native") || raw.contains("photos.native"));
    }

    #[test]
    fn refresh_body_drops_binding_keys_and_forces_app() {
        let raw = "Token=T&assertion_jwt=JWT&it_caveat_types=x&token_binding_alias=y&app=other";
        let body = refresh_body(raw);
        assert!(!body.contains("assertion_jwt"));
        assert!(!body.contains("it_caveat_types"));
        assert!(!body.contains("token_binding_alias"));
        assert!(body.contains("app=com.google.android.apps.photos"));
    }

    #[test]
    fn parse_bearer_requires_auth_and_expiry() {
        let (auth, exp) = parse_bearer("Auth=abc123\nExpiry=4102444800\n").unwrap();
        assert_eq!(auth, "abc123");
        assert_eq!(exp, 4102444800);
        assert!(parse_bearer("Error=BadAuthentication").is_err());
        assert!(parse_bearer("Auth=abc").is_err());
    }

    #[test]
    fn get_upload_token_body_fields() {
        let body = build_get_upload_token(12345);
        let fields = pb_fields(&body);
        assert_eq!(fields.len(), 5);
        assert_eq!(body.first(), Some(&0x08)); // field 1 varint tag
    }

    #[test]
    fn scotty_token_parses_strictly() {
        let mut env = pb_varint_field(1, 2);
        env.extend(pb_bytes_field(2, b"tokbytes"));
        let (f1, f2) = parse_scotty_token(&env).unwrap();
        assert_eq!(f1, 2);
        assert_eq!(f2, b"tokbytes");
        assert!(parse_scotty_token(&pb_bytes_field(2, b"x")).is_err());
    }

    #[test]
    fn remote_and_create_media_key_parsing() {
        // RemoteMatches: f1 { f2 { f2 { f1 "KEY1" } } }
        let leaf = pb_bytes_field(1, b"KEY1");
        let mid = pb_bytes_field(2, &leaf);
        let mid2 = pb_bytes_field(2, &mid);
        let top = pb_bytes_field(1, &mid2);
        assert_eq!(parse_remote_media_key(&top), "KEY1");
        // CreateMediaItemsResponse: f1 { f3 { f1 "KEY2" } }
        let result = pb_bytes_field(1, b"KEY2");
        let item = pb_bytes_field(3, &result);
        let resp = pb_bytes_field(1, &item);
        assert_eq!(parse_create_media_key(&resp), "KEY2");
        assert_eq!(parse_create_media_key(b""), "");
    }

    #[test]
    fn store_roundtrip_in_temp() {
        let dir = std::env::temp_dir().join(format!("gphotos-store-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("gotohp.config");
        let cred = parse_credential(&build_credential("0123456789abcdef", "me@example.com", "MASTER"));
        assert!(save_store_at(&path, std::slice::from_ref(&cred), "me@example.com"));
        let (creds, selected) = load_store_at(&path);
        assert_eq!(creds.len(), 1);
        assert_eq!(creds[0].email, "me@example.com");
        assert_eq!(selected.as_deref(), Some("me@example.com"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }
}


#[cfg(test)]
mod rate_tests {
    use super::*;

    #[test]
    fn rpc_would_block_at_cap() {
        assert!(!rpc_would_block(0, 3));
        assert!(!rpc_would_block(MAX_RPC_PER_MIN - 3, 3));
        assert!(rpc_would_block(MAX_RPC_PER_MIN - 2, 3));
        assert!(rpc_would_block(MAX_RPC_PER_MIN, 1));
    }
}
