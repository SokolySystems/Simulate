//! Non-blocking local LAN HTTP Flight Plan bridge (`:4501`) for ForeFlight, Safari/iPad
//! share sheets, and future custom avionics panels.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};

use super::fpl_format::{
    encode_flightplan_json, encode_foreflight_launch_url, encode_garmin_fpl_xml,
    parse_external_flight_plan,
};
use super::pairing::{Pairing, PairingAnswer};
use crate::connext::plan::json_escape;
use flightdeck_ownship::telemetry::RouteWaypoint;

const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;
const MAX_ACTIVE_HTTP_PEERS: usize = 8;

/// The header that carries the pairing code.
const CODE_HEADER: &str = "x-pairing-code";

/// What the bridge shows of the panel.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    /// The route of the panel.
    pub route: &'a [RouteWaypoint],
    /// Where in it the active leg begins.
    pub active_leg_index: usize,
    /// The aircraft, by name.
    pub vehicle_label: &'a str,
}

/// All that a request can read and change.
struct Asked<'a> {
    now_ms: u64,
    shown: Shown<'a>,
    pairing: &'a mut Pairing,
    adopted: Option<Vec<RouteWaypoint>>,
}

struct HttpRequest<'a> {
    method: &'a str,
    path: &'a str,
    code: Option<&'a str>,
    body: &'a str,
}

struct HttpPeer {
    stream: TcpStream,
    device: IpAddr,
    rx: Vec<u8>,
    tx: Vec<u8>,
    responded: bool,
}

/// Non-blocking single-thread HTTP server integrated into [`super::PanelBridgeServer::step`].
pub struct PanelHttpBridge {
    listener: Option<TcpListener>,
    peers: Vec<HttpPeer>,
}

impl PanelHttpBridge {
    /// Binds the non-blocking HTTP Flight Plan listener when `bind_addr` is `Some`.
    ///
    /// # Errors
    ///
    /// Returns [`std::io::Error`] if binding fails and `fallback_ephemeral` does not recover.
    pub fn bind(bind_addr: Option<SocketAddr>, fallback_ephemeral: bool) -> io::Result<Self> {
        let listener = match bind_addr {
            Some(addr) => {
                let bound = match TcpListener::bind(addr) {
                    Ok(l) => l,
                    Err(err) if err.kind() == ErrorKind::AddrInUse && fallback_ephemeral => {
                        TcpListener::bind(SocketAddr::new(addr.ip(), 0))?
                    }
                    Err(err) => return Err(err),
                };
                bound.set_nonblocking(true)?;
                Some(bound)
            }
            None => None,
        };
        Ok(Self {
            listener,
            peers: Vec::new(),
        })
    }

    /// Actual bound local HTTP socket address, when active.
    #[must_use]
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.listener.as_ref().and_then(|l| l.local_addr().ok())
    }

    /// Accepts HTTP requests, responds to `GET /`, `GET /api/flightplan*`, and `POST /api/flightplan`,
    /// and returns newly adopted [`RouteWaypoint`]s when a valid flight plan was submitted with
    /// the pairing code.
    pub(super) fn poll(
        &mut self,
        now_ms: u64,
        shown: Shown<'_>,
        pairing: &mut Pairing,
    ) -> Option<Vec<RouteWaypoint>> {
        self.accept_pending();
        let mut asked = Asked {
            now_ms,
            shown,
            pairing,
            adopted: None,
        };
        let mut keep = Vec::with_capacity(self.peers.len());
        for mut peer in self.peers.drain(..) {
            if drive_http_peer(&mut peer, &mut asked) {
                keep.push(peer);
            }
        }
        self.peers = keep;
        asked.adopted
    }

    fn accept_pending(&mut self) {
        let Some(ref listener) = self.listener else {
            return;
        };
        loop {
            match listener.accept() {
                Ok((stream, from)) => {
                    if self.peers.len() >= MAX_ACTIVE_HTTP_PEERS {
                        let _ = self.peers.drain(..1);
                    }
                    if stream.set_nonblocking(true).is_err() {
                        continue;
                    }
                    drop(stream.set_nodelay(true));
                    self.peers.push(HttpPeer {
                        stream,
                        device: from.ip(),
                        rx: Vec::with_capacity(1024),
                        tx: Vec::new(),
                        responded: false,
                    });
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
    }
}

fn drive_http_peer(peer: &mut HttpPeer, asked: &mut Asked<'_>) -> bool {
    if !peer.responded {
        let mut buf = [0u8; 4096];
        loop {
            match peer.stream.read(&mut buf) {
                Ok(0) => {
                    if !peer.rx.is_empty() && respond_if_complete(peer, true, asked) {
                        break;
                    }
                    return false;
                }
                Ok(n) => {
                    if peer.rx.len().saturating_add(n) > MAX_HTTP_BODY_BYTES {
                        peer.tx = http_response(
                            "413 Payload Too Large",
                            "text/plain; charset=utf-8",
                            b"payload too large",
                            None,
                        );
                        peer.responded = true;
                        break;
                    }
                    peer.rx.extend_from_slice(buf.get(..n).unwrap_or(&[]));
                    if respond_if_complete(peer, false, asked) {
                        break;
                    }
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(_) => return false,
            }
        }
    }
    while !peer.tx.is_empty() {
        match peer.stream.write(&peer.tx) {
            Ok(0) => return false,
            Ok(written) => {
                let _ = peer.tx.drain(..written);
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => return true,
            Err(_) => return false,
        }
    }
    !peer.responded
}

/// Parse the buffered request; if complete, queue its response and record an
/// adopted route. Returns whether a response was queued.
fn respond_if_complete(peer: &mut HttpPeer, eof: bool, asked: &mut Asked<'_>) -> bool {
    let Some(request) = parse_http_request(&peer.rx, eof) else {
        return false;
    };
    let resp = build_http_response(&request, peer.device, asked);
    peer.tx = resp;
    peer.responded = true;
    true
}

fn parse_http_request(bytes: &[u8], eof: bool) -> Option<HttpRequest<'_>> {
    let text = core::str::from_utf8(bytes).ok()?;
    let (head, body) = text
        .split_once("\r\n\r\n")
        .or_else(|| text.split_once("\n\n"))?;
    let mut lines = head.lines();
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?;
    let target = parts.next()?;
    let path = target.split('?').next().unwrap_or(target);
    let header = |wanted: &str| {
        lines.clone().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case(wanted)
                .then(|| value.trim())
        })
    };
    let content_len = header("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    if !eof && body.len() < content_len {
        return None;
    }
    let trimmed_body = body.get(..content_len.min(body.len())).unwrap_or(body);
    Some(HttpRequest {
        method,
        path,
        code: header(CODE_HEADER),
        body: trimmed_body,
    })
}

fn build_http_response(
    request: &HttpRequest<'_>,
    device: IpAddr,
    asked: &mut Asked<'_>,
) -> Vec<u8> {
    let shown = asked.shown;
    match (request.method, request.path) {
        ("GET", "/" | "/index.html") => {
            paired_or_shown_code(device, asked);
            let html = render_panel_bridge_html(shown.route, shown.vehicle_label);
            http_response("200 OK", "text/html; charset=utf-8", html.as_bytes(), None)
        }
        ("GET", "/api/flightplan") => {
            let json =
                encode_flightplan_json(shown.route, shown.active_leg_index, shown.vehicle_label);
            json_response("200 OK", &json)
        }
        ("GET", "/api/flightplan.fpl") => {
            let xml = encode_garmin_fpl_xml(shown.route, "Simulate Panel");
            http_response(
                "200 OK",
                "application/xml; charset=utf-8",
                xml.as_bytes(),
                Some("attachment; filename=\"simulate-panel.fpl\""),
            )
        }
        ("GET", "/api/pair") => {
            let paired = paired_or_shown_code(device, asked);
            json_response("200 OK", &format!("{{\"paired\":{paired}}}"))
        }
        ("POST", "/api/pair") => match admit(request, device, asked) {
            Ok(()) => json_response("200 OK", "{\"ok\":true}"),
            Err(refusal) => refusal,
        },
        ("POST", "/api/flightplan") => match admit(request, device, asked) {
            Ok(()) => post_flightplan_response(request.body, asked),
            Err(refusal) => refusal,
        },
        _ => http_response(
            "404 Not Found",
            "text/plain; charset=utf-8",
            b"not found",
            None,
        ),
    }
}

/// Whether `device` is paired. For one that is not, the simulator shows the code.
fn paired_or_shown_code(device: IpAddr, asked: &mut Asked<'_>) -> bool {
    let paired = asked.pairing.is_paired(device);
    if !paired {
        asked.pairing.want_code();
    }
    paired
}

/// Looks at the code that comes with every request that changes something, also of a paired
/// device: a page of another site open on it cannot send this header.
fn admit(request: &HttpRequest<'_>, device: IpAddr, asked: &mut Asked<'_>) -> Result<(), Vec<u8>> {
    let Some(code) = request.code else {
        asked.pairing.want_code();
        return Err(json_response(
            "401 Unauthorized",
            "{\"ok\":false,\"error\":\"give the code that the simulator shows\"}",
        ));
    };
    let (status, error) = match asked.pairing.offer(asked.now_ms, device, code) {
        PairingAnswer::Paired => return Ok(()),
        PairingAnswer::Wrong => {
            asked.pairing.want_code();
            (
                "403 Forbidden",
                "this is not the code that the simulator shows",
            )
        }
        PairingAnswer::Paused => (
            "429 Too Many Requests",
            "too many wrong codes, try again in a minute",
        ),
        PairingAnswer::Closed => ("403 Forbidden", "the simulator pairs no devices"),
    };
    Err(json_response(
        status,
        &format!("{{\"ok\":false,\"error\":\"{error}\"}}"),
    ))
}

/// Adopts an external flight plan (ForeFlight link, route string or FPL) and acknowledges it.
fn post_flightplan_response(body: &str, asked: &mut Asked<'_>) -> Vec<u8> {
    let parsed = parse_external_flight_plan(body);
    if parsed.is_empty() {
        return json_response(
            "400 Bad Request",
            "{\"ok\":false,\"error\":\"no valid waypoints or route tokens\"}",
        );
    }
    let route_str: Vec<&str> = parsed.iter().map(|w| w.ident.as_str()).collect();
    let ok = format!(
        "{{\"ok\":true,\"count\":{},\"route_string\":\"{}\"}}",
        parsed.len(),
        json_escape(&route_str.join(" "))
    );
    asked.adopted = Some(parsed);
    json_response("200 OK", &ok)
}

fn json_response(status: &str, json: &str) -> Vec<u8> {
    http_response(
        status,
        "application/json; charset=utf-8",
        json.as_bytes(),
        None,
    )
}

fn http_response(
    status: &str,
    content_type: &str,
    body: &[u8],
    disposition: Option<&str>,
) -> Vec<u8> {
    let extra = disposition
        .map(|d| format!("Content-Disposition: {d}\r\n"))
        .unwrap_or_default();
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    );
    let mut out = header.into_bytes();
    out.extend_from_slice(body);
    out
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn render_panel_bridge_html(route: &[RouteWaypoint], vehicle_label: &str) -> String {
    let ff_url = html_escape(&encode_foreflight_launch_url(route));
    let vehicle = html_escape(vehicle_label);
    let raw_summary: String = if route.is_empty() {
        String::from("No active panel route")
    } else {
        route
            .iter()
            .map(|w| w.ident.as_str())
            .collect::<Vec<_>>()
            .join(" -> ")
    };
    let route_summary = html_escape(&raw_summary);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Simulate Panel Flight Plan Bridge</title><style>body{{font-family:-apple-system,system-ui,sans-serif;background:#0b111a;color:#e8eef6;margin:20px;line-height:1.45}}.card{{background:#131d2b;border:1px solid #26384f;border-radius:14px;padding:16px;margin-bottom:16px}}h1{{font-size:19px;margin:0 0 8px}}p{{color:#9bb0c9;margin:6px 0}}textarea{{width:100%;box-sizing:border-box;min-height:92px;background:#0b111a;color:#f3f7fc;border:1px solid #2d425c;border-radius:10px;padding:10px;font-family:ui-monospace,monospace}}button,a.btn{{display:inline-block;background:#1d7afc;color:#fff;text-decoration:none;border:0;border-radius:10px;padding:10px 14px;font-weight:600;margin:8px 8px 0 0;cursor:pointer}}a.sec{{background:#243449}}</style></head><body><div class=\"card\"><h1>Simulate Panel Bridge ({vehicle})</h1><p>Active Panel Route: <strong>{route_summary}</strong></p><a class=\"btn\" href=\"{ff_url}\">Open in ForeFlight</a><a class=\"btn sec\" href=\"/api/flightplan.fpl\">Download .fpl</a></div><div class=\"card\"><h1>Pair This Device</h1><p>Give the code that the simulator shows on its EFB. The flight plans that an EFB app on this device sends are then taken too, until the simulator ends.</p><input id=\"code\" inputmode=\"numeric\" autocomplete=\"off\" maxlength=\"6\" placeholder=\"000000\"><button onclick=\"pair()\">Pair</button><p id=\"ps\"></p></div><div class=\"card\"><h1>Send Route to Simulate Panel</h1><p>Paste a ForeFlight link, route string (e.g. KDOV KEWR), or .fpl / .gpx file content:</p><textarea id=\"inp\" placeholder=\"KDOV TEB KEWR or foreflightmobile://...\"></textarea><input type=\"file\" id=\"file\" accept=\".fpl,.gpx,.txt\" style=\"display:block;margin-top:8px\"><button onclick=\"send()\">Send to Panel &amp; Engage LNAV</button><p id=\"st\"></p></div><script>document.getElementById('file').addEventListener('change',async e=>{{const f=e.target.files[0];if(f)document.getElementById('inp').value=await f.text();}});async function post(path,body){{const r=await fetch(path,{{method:'POST',body,headers:{{'X-Pairing-Code':document.getElementById('code').value.trim()}}}});return r.json();}}async function pair(){{const j=await post('/api/pair','');document.getElementById('ps').textContent=j.ok?'Paired':('Error: '+j.error);}}async function send(){{const body=document.getElementById('inp').value;const j=await post('/api/flightplan',body);document.getElementById('st').textContent=j.ok?('Loaded '+j.count+' wpts: '+j.route_string):('Error: '+j.error);}}</script></body></html>"
    )
}
