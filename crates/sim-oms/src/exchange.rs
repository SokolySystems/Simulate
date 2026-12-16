//! OMS Data Exchanges, strict URI validation (Table 6.3-7), and hardware Special Signals.

use serde::{Deserialize, Serialize};

use crate::OmsError;

/// OMS four fundamental data-sharing patterns (§6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DataSharingPattern {
    /// Decoupled one-to-many topic publication / subscription.
    PublishSubscribe,
    /// Synchronous or correlated request / reply transaction.
    RequestReply,
    /// Continuous real-time streaming (e.g., VITA 49 IQ, RTP video).
    Streaming,
    /// Asynchronous bulk file or imagery transfer.
    FileTransfer,
}

/// Physical data transfer mechanism backing an OMS exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DataTransferKind {
    /// Packetized UDP/TCP/RTP streaming transport.
    Streaming,
    /// Discrete file-based object transfer (`http`, `https`, `ftp`, `nfs`, etc.).
    File,
    /// Host zero-copy shared memory ring.
    SharedMemory,
    /// Direct RDMA fabric memory region (`rdma://`).
    Rdma,
}

/// Normative OMS URI schemes listed in Table 6.3-7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OmsUriScheme {
    /// `tcp://<host>:<port>/...`
    Tcp,
    /// `udp://<host>:<port>/...`
    Udp,
    /// `ftp://...`
    Ftp,
    /// `ftps://...`
    Ftps,
    /// `http://...` (queries and fragments forbidden per `STD-006938`)
    Http,
    /// `https://...` (queries and fragments forbidden per `STD-006942`)
    Https,
    /// `nfs://...`
    Nfs,
    /// `tftp://...`
    Tftp,
    /// `jpip://...`
    Jpip,
    /// `rtp://...`
    Rtp,
    /// `rdma://<host>:<offset>:<size>/...`
    Rdma,
}

/// Validated OMS URI complying with Table 6.3-7 and `STD-005001` / `STD-006938` / `STD-006942`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OmsUri {
    scheme: OmsUriScheme,
    raw: String,
    host: String,
    port: Option<u16>,
    rdma_offset: Option<u64>,
    rdma_size: Option<u64>,
}

impl OmsUri {
    /// Parses and validates an OMS URI string.
    pub fn parse(raw: &str) -> Result<Self, OmsError> {
        if raw.is_empty() || raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(invalid_uri(
                raw,
                "empty or contains whitespace/control characters",
            ));
        }
        let Some((scheme_str, rest)) = raw.split_once("://") else {
            return Err(invalid_uri(raw, "missing `://` scheme delimiter"));
        };
        let scheme = parse_scheme(scheme_str, raw)?;
        if matches!(scheme, OmsUriScheme::Http | OmsUriScheme::Https)
            && (raw.contains('?') || raw.contains('#'))
        {
            return Err(invalid_uri(
                raw,
                "HTTP/HTTPS URIs must not contain `?` queries or `#` fragments (STD-006938/006942)",
            ));
        }
        let authority = rest.split('/').next().unwrap_or("");
        if authority.is_empty() {
            return Err(invalid_uri(raw, "missing host authority"));
        }
        parse_authority(scheme, raw, authority)
    }

    /// Returns the parsed OMS URI scheme.
    #[must_use]
    pub const fn scheme(&self) -> OmsUriScheme {
        self.scheme
    }

    /// Returns the full validated URI string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.raw
    }

    /// Returns the host authority component.
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Returns the TCP/UDP/HTTP port when specified.
    #[must_use]
    pub const fn port(&self) -> Option<u16> {
        self.port
    }

    /// Returns `(offset, size)` for `rdma://` URIs.
    #[must_use]
    pub const fn rdma_region(&self) -> Option<(u64, u64)> {
        match (self.rdma_offset, self.rdma_size) {
            (Some(offset), Some(size)) => Some((offset, size)),
            _ => None,
        }
    }
}

fn parse_scheme(scheme_str: &str, raw: &str) -> Result<OmsUriScheme, OmsError> {
    match scheme_str.to_ascii_lowercase().as_str() {
        "tcp" => Ok(OmsUriScheme::Tcp),
        "udp" => Ok(OmsUriScheme::Udp),
        "ftp" => Ok(OmsUriScheme::Ftp),
        "ftps" => Ok(OmsUriScheme::Ftps),
        "http" => Ok(OmsUriScheme::Http),
        "https" => Ok(OmsUriScheme::Https),
        "nfs" => Ok(OmsUriScheme::Nfs),
        "tftp" => Ok(OmsUriScheme::Tftp),
        "jpip" => Ok(OmsUriScheme::Jpip),
        "rtp" => Ok(OmsUriScheme::Rtp),
        "rdma" => Ok(OmsUriScheme::Rdma),
        _ => Err(invalid_uri(raw, "unsupported OMS URI scheme")),
    }
}

fn parse_authority(scheme: OmsUriScheme, raw: &str, authority: &str) -> Result<OmsUri, OmsError> {
    if scheme == OmsUriScheme::Rdma {
        let mut parts = authority.split(':');
        let host = parts.next().unwrap_or("");
        let offset_str = parts.next().unwrap_or("");
        let size_str = parts.next().unwrap_or("");
        if host.is_empty() || parts.next().is_some() {
            return Err(invalid_uri(
                raw,
                "rdma URI authority must be `<host>:<offset>:<size>`",
            ));
        }
        let offset = offset_str
            .parse::<u64>()
            .map_err(|_| invalid_uri(raw, "invalid RDMA byte offset"))?;
        let size = size_str
            .parse::<u64>()
            .map_err(|_| invalid_uri(raw, "invalid RDMA region size"))?;
        if size == 0 {
            return Err(invalid_uri(raw, "RDMA region size must be > 0"));
        }
        return Ok(OmsUri {
            scheme,
            raw: raw.to_string(),
            host: host.to_string(),
            port: None,
            rdma_offset: Some(offset),
            rdma_size: Some(size),
        });
    }

    let (host, port) = if let Some((h, p_str)) = authority.rsplit_once(':') {
        let port = p_str
            .parse::<u16>()
            .map_err(|_| invalid_uri(raw, "invalid numeric port"))?;
        if port == 0 {
            return Err(invalid_uri(raw, "port must be > 0"));
        }
        (h, Some(port))
    } else {
        (authority, None)
    };

    if host.is_empty() {
        return Err(invalid_uri(raw, "empty host component"));
    }
    if matches!(
        scheme,
        OmsUriScheme::Tcp | OmsUriScheme::Udp | OmsUriScheme::Rtp
    ) && port.is_none()
    {
        return Err(invalid_uri(raw, "tcp/udp/rtp URIs require `<host>:<port>`"));
    }
    Ok(OmsUri {
        scheme,
        raw: raw.to_string(),
        host: host.to_string(),
        port,
        rdma_offset: None,
        rdma_size: None,
    })
}

fn invalid_uri(raw: &str, reason: &str) -> OmsError {
    OmsError::InvalidUri {
        uri: raw.to_string(),
        reason: reason.to_string(),
    }
}

/// OMS hardware Special Signals carried alongside CAL messages (§6.3 / §6.2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpecialSignal {
    /// Hardware zeroize / Classified Data Erase trigger pulse.
    ZeroizePulse,
    /// Shared-aperture RF blanking strobe protecting sensitive receivers.
    BlankingPulse,
    /// Precision 1PPS / PTTI hardware synchronization edge.
    PpsSyncPulse,
    /// Explicit transmit inhibit pulse for RF/EMSO look-thru windows.
    TransmitInhibit,
}
