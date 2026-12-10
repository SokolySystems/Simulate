//! Ephemeral `< 3 h` root tileset session reuse across local dev restarts.
//!
//! Only the small `root.json` session response (which carries Google's opaque session ID) is
//! reused within the official 3-hour session window so iterative restarts do not burn daily
//! root-request quota. Neither API keys / OAuth tokens nor 3D tile meshes / textures are ever
//! written to disk; entries are keyed by a one-way salted 128-bit fingerprint.

#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(not(target_arch = "wasm32"))]
use serde::{Deserialize, Serialize};

#[cfg(not(target_arch = "wasm32"))]
use super::auth::GoogleTilesAuth;
use super::auth::GoogleTilesConfig;

/// Maximum root-session age reused locally (2 h 45 m, strictly below Google's 3-hour window).
#[cfg(any(not(target_arch = "wasm32"), test))]
pub(crate) const MAX_SESSION_AGE_SECS: u64 = 9_900;

/// Opt-out environment variable disabling local root-session reuse.
#[cfg(not(target_arch = "wasm32"))]
const DISABLE_ENV: &str = "SIMULATE_GOOGLE_3DTILES_NO_SESSION_REUSE";

/// Reused root tileset bytes and elapsed age since original server fetch.
pub(crate) struct LoadedRootSession {
    pub(crate) root_json: Vec<u8>,
    pub(crate) age_secs: u64,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Serialize, Deserialize)]
struct CachedRootSession {
    fetched_at_unix_s: u64,
    auth_fingerprint: String,
    root_url: String,
    root_json: String,
}

/// Computes a non-reversible 128-bit hex fingerprint of `(root_url, auth)` without storing secrets.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn auth_fingerprint(cfg: &GoogleTilesConfig) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0xaf63_bd4c_8601_b7df;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            h1 ^= u64::from(b);
            h1 = h1.wrapping_mul(0x0100_0000_01b3);
            h2 ^= u64::from(b).wrapping_add(0x9e);
            h2 = h2.wrapping_mul(0x0100_0000_01b3).rotate_left(13);
        }
        h1 ^= 0xff;
        h2 ^= 0x55;
    };
    feed(cfg.root_url.as_bytes());
    match &cfg.auth {
        GoogleTilesAuth::ApiKey(secret) => {
            feed(b"api-key");
            feed(secret.expose().as_bytes());
        }
        GoogleTilesAuth::OAuthBearer {
            access_token,
            user_project,
        } => {
            feed(b"oauth-bearer");
            feed(user_project.as_bytes());
            feed(access_token.expose().as_bytes());
        }
    }
    format!("{h1:016x}{h2:016x}")
}

/// Loads a valid `< 3h` cached `root.json` response for `cfg`, if available and enabled.
pub(crate) fn load_valid_root_session(cfg: &GoogleTilesConfig) -> Option<LoadedRootSession> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if cfg!(test) || std::env::var_os(DISABLE_ENV).is_some() {
            return None;
        }
        load_valid_at_path(&default_cache_path(), cfg, unix_now_s())
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = cfg;
        None
    }
}

/// Persists a freshly fetched `root.json` payload for reuse within the 3-hour window.
pub(crate) fn save_root_session(cfg: &GoogleTilesConfig, root_bytes: &[u8]) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if cfg!(test) || std::env::var_os(DISABLE_ENV).is_some() {
            return;
        }
        save_at_path(&default_cache_path(), cfg, root_bytes, unix_now_s());
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (cfg, root_bytes);
    }
}

/// Deletes any locally stored root session (for instance after an inherited session HTTP 400/401/403).
pub(crate) fn invalidate_root_session() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if cfg!(test) || std::env::var_os(DISABLE_ENV).is_some() {
            return;
        }
        let path = default_cache_path();
        if path.exists()
            && let Err(err) = std::fs::remove_file(path)
        {
            tracing::debug!(?err, "failed removing stale Google 3D Tiles root session");
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn default_cache_path() -> PathBuf {
    std::env::temp_dir().join("simulate-google-3dtiles-root-session.json")
}

#[cfg(not(target_arch = "wasm32"))]
fn unix_now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn load_valid_at_path(
    path: &Path,
    cfg: &GoogleTilesConfig,
    now_unix_s: u64,
) -> Option<LoadedRootSession> {
    let raw = std::fs::read_to_string(path).ok()?;
    let entry: CachedRootSession = serde_json::from_str(&raw).ok()?;
    if entry.root_url != cfg.root_url || entry.auth_fingerprint != auth_fingerprint(cfg) {
        return None;
    }
    let age_secs = now_unix_s.checked_sub(entry.fetched_at_unix_s)?;
    if age_secs >= MAX_SESSION_AGE_SECS || entry.root_json.is_empty() {
        return None;
    }
    Some(LoadedRootSession {
        root_json: entry.root_json.into_bytes(),
        age_secs,
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn save_at_path(
    path: &Path,
    cfg: &GoogleTilesConfig,
    root_bytes: &[u8],
    now_unix_s: u64,
) {
    let Ok(root_json) = std::str::from_utf8(root_bytes) else {
        return;
    };
    let entry = CachedRootSession {
        fetched_at_unix_s: now_unix_s,
        auth_fingerprint: auth_fingerprint(cfg),
        root_url: cfg.root_url.clone(),
        root_json: root_json.to_owned(),
    };
    let Ok(serialized) = serde_json::to_string(&entry) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if write_restricted_file(&tmp, serialized.as_bytes()).is_ok()
        && let Err(err) = std::fs::rename(&tmp, path)
    {
        tracing::debug!(?err, "failed persisting Google 3D Tiles root session");
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn write_restricted_file(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(contents)
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, contents)
    }
}
