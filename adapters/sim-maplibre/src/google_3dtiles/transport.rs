//! Zero-disk-cache async HTTP transport for Google Photorealistic 3D Tiles (Native + WASM).

use std::sync::mpsc::{self, Receiver, Sender};

use glam::DMat4;

use crate::SharedMapRuntime;

use super::{
    auth::{GoogleTilesAuth, apply_auth_url, redact_url},
    glb::{DecodedGlbTile, decode_glb_tile},
};

/// Kind of payload requested for a 3D Tiles node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum FetchKind {
    RootTileset,
    ChildTileset {
        tile_idx: usize,
    },
    TileGlb {
        tile_idx: usize,
        world_from_local: DMat4,
    },
}

/// Typed completion payload already decoded off-thread for `.glb` tiles.
pub(crate) enum FetchPayload {
    Bytes(Vec<u8>),
    DecodedGlb(Box<DecodedGlbTile>),
}

/// Completed HTTP fetch event sent back to the manager.
pub(crate) struct FetchCompletion {
    pub(crate) generation: u64,
    pub(crate) kind: FetchKind,
    pub(crate) source_url: String,
    pub(crate) result: Result<FetchPayload, FetchError>,
}

/// Redacted HTTP error for 3D Tiles requests.
#[derive(Debug, Clone)]
pub(crate) struct FetchError {
    pub(crate) status: Option<u16>,
    pub(crate) retry_after_s: Option<u64>,
    pub(crate) message: String,
}

/// Non-blocking HTTP fetcher that never writes Google tiles to disk or browser storage.
pub(crate) struct TilesTransport {
    tx: Sender<FetchCompletion>,
    rx: Receiver<FetchCompletion>,
    #[cfg(not(target_arch = "wasm32"))]
    client: reqwest::Client,
}

impl TilesTransport {
    /// Creates a new transport channel.
    pub(crate) fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            #[cfg(not(target_arch = "wasm32"))]
            client: build_native_client(),
        }
    }

    /// Dispatches an asynchronous fetch onto the platform runtime (Tokio on native, browser `fetch` on WASM).
    pub(crate) fn spawn_fetch(
        &self,
        runtime: &SharedMapRuntime,
        generation: u64,
        kind: FetchKind,
        raw_url: String,
        auth: &GoogleTilesAuth,
    ) {
        let full_url = apply_auth_url(&raw_url, auth);
        let safe_url = redact_url(&raw_url);
        let tx = self.tx.clone();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let client = self.client.clone();
            let auth = auth.clone();
            let safe_clone = safe_url.clone();
            runtime.spawn_detached(async move {
                let bytes_res = fetch_native(&client, &full_url, &safe_url, &auth).await;
                let result = finish_payload_native(kind, &safe_clone, bytes_res).await;
                let _sent = tx.send(FetchCompletion {
                    generation,
                    kind,
                    source_url: raw_url,
                    result,
                });
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = runtime;
            let auth = auth.clone();
            let safe_clone = safe_url.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let bytes_res = fetch_wasm(&full_url, &safe_url, &auth).await;
                let result = finish_payload_sync(kind, &safe_clone, bytes_res);
                let _sent = tx.send(FetchCompletion {
                    generation,
                    kind,
                    source_url: raw_url,
                    result,
                });
            });
        }
    }

    /// Drains all completed responses ready since the previous frame.
    pub(crate) fn drain(&self) -> Vec<FetchCompletion> {
        let mut out = Vec::new();
        while let Ok(item) = self.rx.try_recv() {
            out.push(item);
        }
        out
    }
}

#[cfg(not(target_arch = "wasm32"))]
async fn fetch_native(
    client: &reqwest::Client,
    full_url: &str,
    safe_url: &str,
    auth: &GoogleTilesAuth,
) -> Result<Vec<u8>, FetchError> {
    let mut req = client
        .get(full_url)
        .header(reqwest::header::CACHE_CONTROL, "no-store");
    if let GoogleTilesAuth::OAuthBearer {
        access_token,
        user_project,
    } = auth
    {
        req = req
            .bearer_auth(access_token.expose())
            .header("X-Goog-User-Project", user_project);
    }
    let resp = req.send().await.map_err(|err| {
        let source = std::error::Error::source(&err)
            .map(|cause| format!(" ({cause})"))
            .unwrap_or_default();
        FetchError {
            status: err.status().map(|s| s.as_u16()),
            retry_after_s: None,
            message: redact_url(&format!(
                "3D tile request failed for {safe_url}: {err}{source}"
            )),
        }
    })?;
    let status = resp.status();
    if !status.is_success() {
        let retry_after_s = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok());
        return Err(FetchError {
            status: Some(status.as_u16()),
            retry_after_s,
            message: format!("HTTP {} from {safe_url}", status.as_u16()),
        });
    }
    let bytes = resp.bytes().await.map_err(|err| FetchError {
        status: Some(status.as_u16()),
        retry_after_s: None,
        message: redact_url(&format!(
            "reading 3D tile body from {safe_url} failed: {err}"
        )),
    })?;
    Ok(bytes.to_vec())
}

#[cfg(target_arch = "wasm32")]
fn wasm_fetch_err(status: Option<u16>, msg: String) -> FetchError {
    FetchError {
        status,
        retry_after_s: None,
        message: msg,
    }
}

#[cfg(target_arch = "wasm32")]
fn build_wasm_init(
    safe_url: &str,
    auth: &GoogleTilesAuth,
) -> Result<web_sys::RequestInit, FetchError> {
    let init = web_sys::RequestInit::new();
    init.set_method("GET");
    init.set_mode(web_sys::RequestMode::Cors);
    init.set_cache(web_sys::RequestCache::NoStore);
    if let GoogleTilesAuth::OAuthBearer {
        access_token,
        user_project,
    } = auth
    {
        let headers = web_sys::Headers::new()
            .map_err(|_| wasm_fetch_err(None, format!("creating headers failed for {safe_url}")))?;
        headers
            .set(
                "Authorization",
                &format!("Bearer {}", access_token.expose()),
            )
            .map_err(|_| {
                wasm_fetch_err(None, format!("setting Authorization failed for {safe_url}"))
            })?;
        headers
            .set("X-Goog-User-Project", user_project)
            .map_err(|_| {
                wasm_fetch_err(
                    None,
                    format!("setting X-Goog-User-Project failed for {safe_url}"),
                )
            })?;
        init.set_headers(&headers);
    }
    Ok(init)
}

#[cfg(target_arch = "wasm32")]
async fn fetch_wasm(
    full_url: &str,
    safe_url: &str,
    auth: &GoogleTilesAuth,
) -> Result<Vec<u8>, FetchError> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    let window = web_sys::window().ok_or_else(|| {
        wasm_fetch_err(None, format!("no browser Window available for {safe_url}"))
    })?;
    let init = build_wasm_init(safe_url, auth)?;
    let request = web_sys::Request::new_with_str_and_init(full_url, &init)
        .map_err(|_| wasm_fetch_err(None, format!("building Request failed for {safe_url}")))?;
    let resp_val = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|_| wasm_fetch_err(None, format!("network fetch failed for {safe_url}")))?;
    let resp: web_sys::Response = resp_val
        .dyn_into()
        .map_err(|_| wasm_fetch_err(None, format!("invalid Response object for {safe_url}")))?;
    let status = resp.status();
    if !resp.ok() {
        let retry_after_s = resp
            .headers()
            .get("retry-after")
            .ok()
            .flatten()
            .and_then(|s| s.trim().parse::<u64>().ok());
        return Err(FetchError {
            status: Some(status),
            retry_after_s,
            message: format!("HTTP {status} from {safe_url}"),
        });
    }
    let buf_promise = resp.array_buffer().map_err(|_| {
        wasm_fetch_err(
            Some(status),
            format!("reading arrayBuffer failed for {safe_url}"),
        )
    })?;
    let buf_val = JsFuture::from(buf_promise).await.map_err(|_| {
        wasm_fetch_err(
            Some(status),
            format!("awaiting arrayBuffer failed for {safe_url}"),
        )
    })?;
    Ok(js_sys::Uint8Array::new(&buf_val).to_vec())
}

#[cfg(not(target_arch = "wasm32"))]
async fn finish_payload_native(
    kind: FetchKind,
    safe_url: &str,
    bytes_res: Result<Vec<u8>, FetchError>,
) -> Result<FetchPayload, FetchError> {
    let bytes = bytes_res?;
    let FetchKind::TileGlb {
        world_from_local, ..
    } = kind
    else {
        return Ok(FetchPayload::Bytes(bytes));
    };
    let decoded = tokio::task::spawn_blocking(move || decode_glb_tile(&bytes, world_from_local))
        .await
        .map_err(|err| FetchError {
            status: None,
            retry_after_s: None,
            message: redact_url(&format!(
                "GLB decode task join failed for {safe_url}: {err}"
            )),
        })?
        .map_err(|err| FetchError {
            status: None,
            retry_after_s: None,
            message: redact_url(&format!("3D tile GLB decode failed for {safe_url}: {err}")),
        })?;
    Ok(FetchPayload::DecodedGlb(Box::new(decoded)))
}

#[cfg(target_arch = "wasm32")]
fn finish_payload_sync(
    kind: FetchKind,
    safe_url: &str,
    bytes_res: Result<Vec<u8>, FetchError>,
) -> Result<FetchPayload, FetchError> {
    let bytes = bytes_res?;
    let FetchKind::TileGlb {
        world_from_local, ..
    } = kind
    else {
        return Ok(FetchPayload::Bytes(bytes));
    };
    let decoded = decode_glb_tile(&bytes, world_from_local).map_err(|err| FetchError {
        status: None,
        retry_after_s: None,
        message: redact_url(&format!("3D tile GLB decode failed for {safe_url}: {err}")),
    })?;
    Ok(FetchPayload::DecodedGlb(Box::new(decoded)))
}

#[cfg(not(target_arch = "wasm32"))]
fn build_native_client() -> reqwest::Client {
    let mut builder = reqwest::Client::builder();
    for env_name in ["SSL_CERT_FILE", "REQUESTS_CA_BUNDLE"] {
        let Some(path) = std::env::var_os(env_name).filter(|value| !value.is_empty()) else {
            continue;
        };
        let Ok(pem) = std::fs::read(path) else {
            continue;
        };
        if let Ok(certs) = reqwest::Certificate::from_pem_bundle(&pem) {
            for cert in certs {
                builder = builder.add_root_certificate(cert);
            }
        }
    }
    builder.build().unwrap_or_else(|_| reqwest::Client::new())
}
