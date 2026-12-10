//! In-memory secret credentials, Google 3D Tiles configuration, and URL redaction.

use std::fmt;

use zeroize::Zeroize;

/// Default Google Maps Platform Photorealistic 3D Tiles root endpoint.
pub const DEFAULT_GOOGLE_3DTILES_ROOT_URL: &str =
    "https://tile.googleapis.com/v1/3dtiles/root.json";

/// Secret string held strictly in memory, zeroized on drop, and redacted in `Debug`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    /// Wraps `secret` in a zeroize-on-drop container.
    #[must_use]
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    /// Returns `true` when the secret holds no characters.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Number of Unicode scalar characters stored in the secret (never exposes content).
    #[must_use]
    pub fn char_count(&self) -> usize {
        self.0.chars().count()
    }

    /// Pushes one character onto the secret buffer.
    pub fn push(&mut self, ch: char) {
        self.0.push(ch);
    }

    /// Removes the last character from the secret buffer, returning whether one existed.
    pub fn pop(&mut self) -> bool {
        self.0.pop().is_some()
    }

    /// Clears and zeroizes the underlying buffer.
    pub fn clear(&mut self) {
        self.0.zeroize();
    }

    /// Returns the raw secret slice strictly for outbound authentication requests.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// Authentication method for OGC 3D Tiles HTTP requests.
#[derive(Clone, PartialEq, Eq)]
pub enum GoogleTilesAuth {
    /// Bring-Your-Own-Key mode (`?key=<API_KEY>` query parameter).
    ApiKey(SecretString),
    /// Short-lived OAuth 2.0 Bearer token (`Authorization` + `X-Goog-User-Project` headers).
    OAuthBearer {
        /// Short-lived OAuth access token minted by the production auth server.
        access_token: SecretString,
        /// Billing-enabled Google Cloud project ID or number.
        user_project: String,
    },
}

impl fmt::Debug for GoogleTilesAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ApiKey(_) => f.debug_tuple("ApiKey").field(&"<redacted>").finish(),
            Self::OAuthBearer { user_project, .. } => f
                .debug_struct("OAuthBearer")
                .field("access_token", &"<redacted>")
                .field("user_project", user_project)
                .finish(),
        }
    }
}

/// Runtime configuration for Google Photorealistic 3D Tiles streaming.
#[derive(Clone, Debug, PartialEq)]
pub struct GoogleTilesConfig {
    /// Root `tileset.json` endpoint.
    pub root_url: String,
    /// Authentication credential used for root and child requests.
    pub auth: GoogleTilesAuth,
    /// Target maximum screen-space error in pixels before descending to finer LODs.
    pub max_sse_px: f64,
    /// Maximum number of decoded tiles retained in CPU/GPU memory.
    pub max_resident_tiles: usize,
    /// Maximum concurrent tile HTTP requests.
    pub max_concurrent_fetches: usize,
    /// Optional vertical datum alignment offset in metres added to ECEF-derived height.
    pub vertical_offset_m: f64,
}

impl GoogleTilesConfig {
    /// Builds a standard BYOK configuration targeting [`DEFAULT_GOOGLE_3DTILES_ROOT_URL`].
    #[must_use]
    pub fn byok(api_key: SecretString) -> Self {
        Self {
            root_url: DEFAULT_GOOGLE_3DTILES_ROOT_URL.to_owned(),
            auth: GoogleTilesAuth::ApiKey(api_key),
            max_sse_px: 16.0,
            max_resident_tiles: 2_048,
            max_concurrent_fetches: 8,
            vertical_offset_m: 0.0,
        }
    }

    /// Builds a production OAuth Bearer configuration targeting [`DEFAULT_GOOGLE_3DTILES_ROOT_URL`].
    #[must_use]
    pub fn oauth_bearer(access_token: SecretString, user_project: String) -> Self {
        Self {
            root_url: DEFAULT_GOOGLE_3DTILES_ROOT_URL.to_owned(),
            auth: GoogleTilesAuth::OAuthBearer {
                access_token,
                user_project,
            },
            max_sse_px: 16.0,
            max_resident_tiles: 2_048,
            max_concurrent_fetches: 8,
            vertical_offset_m: 0.0,
        }
    }
}

/// Extracts a `session=<val>` query parameter from `uri`, if present.
pub(crate) fn extract_session_param(uri: &str) -> Option<String> {
    let (_, query) = uri.split_once('?')?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == "session"
            && !v.is_empty()
        {
            return Some(v.to_owned());
        }
    }
    None
}

/// Resolves `child_uri` relative to `base_url` and propagates `inherited_session` when needed.
pub(crate) fn resolve_child_uri(
    base_url: &str,
    child_uri: &str,
    inherited_session: Option<&str>,
) -> Option<String> {
    let resolved = resolve_base(base_url, child_uri)?;
    let has_session = extract_session_param(&resolved).is_some();
    match inherited_session {
        Some(session) if !has_session && !session.is_empty() => {
            Some(append_query_param(&resolved, "session", session))
        }
        _ => Some(resolved),
    }
}

fn resolve_base(base_url: &str, child_uri: &str) -> Option<String> {
    if child_uri.starts_with("https://") || child_uri.starts_with("http://") {
        return Some(child_uri.to_owned());
    }
    let base_no_query = base_url.split('?').next().unwrap_or(base_url);
    let scheme_end = base_no_query.find("://")?;
    let after_scheme = scheme_end.saturating_add(3);
    let host_end = base_no_query
        .get(after_scheme..)?
        .find('/')
        .map_or(base_no_query.len(), |i| after_scheme.saturating_add(i));
    let origin = base_no_query.get(..host_end)?;
    if child_uri.starts_with('/') {
        return Some(format!("{origin}{child_uri}"));
    }
    let dir_end = base_no_query.rfind('/').unwrap_or(host_end);
    let dir = base_no_query.get(..=dir_end).unwrap_or(origin);
    Some(format!("{dir}{child_uri}"))
}

/// Attaches authentication query parameters (for API-key mode) without duplicating `key=`.
pub(crate) fn apply_auth_url(url: &str, auth: &GoogleTilesAuth) -> String {
    match auth {
        GoogleTilesAuth::ApiKey(key) => {
            if has_query_param(url, "key") {
                url.to_owned()
            } else {
                append_query_param(url, "key", key.expose())
            }
        }
        GoogleTilesAuth::OAuthBearer { .. } => url.to_owned(),
    }
}

fn has_query_param(url: &str, key: &str) -> bool {
    let Some((_, query)) = url.split_once('?') else {
        return false;
    };
    query
        .split('&')
        .any(|pair| pair.split_once('=').is_some_and(|(k, _)| k == key))
}

fn append_query_param(url: &str, key: &str, value: &str) -> String {
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}{key}={value}")
}

/// Strips sensitive query values (`key`, `session`, `access_token`, `token`) from `url`.
#[must_use]
pub fn redact_url(url: &str) -> String {
    let Some((base, query)) = url.split_once('?') else {
        return url.to_owned();
    };
    let mut out = String::with_capacity(url.len());
    out.push_str(base);
    out.push('?');
    for (idx, pair) in query.split('&').enumerate() {
        if idx > 0 {
            out.push('&');
        }
        if let Some((k, v)) = pair.split_once('=') {
            out.push_str(k);
            out.push('=');
            if matches!(k, "key" | "session" | "access_token" | "token") {
                out.push_str("<redacted>");
            } else {
                out.push_str(v);
            }
        } else {
            out.push_str(pair);
        }
    }
    out
}
