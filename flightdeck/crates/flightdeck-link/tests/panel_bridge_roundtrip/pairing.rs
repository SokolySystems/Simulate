//! Flight plans are taken from paired devices alone.

use std::error::Error;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

use flightdeck_link::connext::ConnextIngestor;
use flightdeck_link::panel_bridge::{PairingCode, PanelBridgeConfig, PanelBridgeServer};

use super::{sample_route, sample_telemetry_frame, step_tcp_client};

/// The code of these tests.
pub const CODE: u64 = 40_917;

/// Sends `request` to the page of `server`, and returns the answer and whether a flight plan was
/// taken.
fn ask(server: &mut PanelBridgeServer, request: &str) -> Result<(String, bool), Box<dyn Error>> {
    let mut client = TcpStream::connect(server.local_http_addr().ok_or("no page")?)?;
    client.set_read_timeout(Some(Duration::from_secs(2)))?;
    client.write_all(request.as_bytes())?;
    let mut taken = false;
    for _ in 0..10 {
        taken |= server.step(0, &sample_telemetry_frame()).is_some();
        thread::sleep(Duration::from_millis(2));
    }
    let mut answer = String::new();
    let _ = client.read_to_string(&mut answer)?;
    Ok((answer, taken))
}

fn post(path: &str, code: &str, body: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\n{code}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

/// Pairs this computer with `server`, whose code is [`CODE`].
pub fn pair(server: &mut PanelBridgeServer) -> Result<(), Box<dyn Error>> {
    let code = format!("X-Pairing-Code: {CODE:06}\r\n");
    let (answer, _) = ask(server, &post("/api/pair", &code, ""))?;
    assert!(answer.contains("200 OK"), "{answer}");
    assert_eq!(server.paired_count(), 1);
    Ok(())
}

fn server() -> Result<PanelBridgeServer, Box<dyn Error>> {
    Ok(PanelBridgeServer::bind(PanelBridgeConfig {
        tcp_bind: Some("127.0.0.1:0".parse()?),
        http_bind: Some("127.0.0.1:0".parse()?),
        pairing_code: Some(PairingCode::from_random(CODE)),
        ..PanelBridgeConfig::default()
    })?)
}

#[test]
fn the_page_takes_a_flight_plan_only_with_the_code() -> Result<(), Box<dyn Error>> {
    let mut server = server()?;
    for (code, status) in [("", "401"), ("X-Pairing-Code: 000000\r\n", "403")] {
        let (answer, taken) = ask(&mut server, &post("/api/flightplan", code, "KDOV KEWR"))?;
        assert!(answer.contains(status) && !taken, "{answer}");
        assert!(server.take_code_wanted());
    }
    pair(&mut server)?;
    // Another site that is open on the paired device does not know the code either.
    let (answer, taken) = ask(&mut server, &post("/api/flightplan", "", "KDOV KEWR"))?;
    assert!(answer.contains("401") && !taken, "{answer}");
    assert!(!answer.contains("Access-Control-Allow"), "{answer}");
    Ok(())
}

#[test]
fn a_device_can_ask_whether_it_is_paired() -> Result<(), Box<dyn Error>> {
    let mut server = server()?;
    let question = "GET /api/pair HTTP/1.1\r\nHost: localhost\r\n\r\n";
    let (answer, _) = ask(&mut server, question)?;
    assert!(answer.ends_with("{\"paired\":false}"), "{answer}");
    assert!(server.take_code_wanted(), "the crew is shown the code");
    pair(&mut server)?;
    let (answer, _) = ask(&mut server, question)?;
    assert!(answer.ends_with("{\"paired\":true}"), "{answer}");
    assert!(!server.take_code_wanted());
    Ok(())
}

#[test]
fn the_link_takes_a_flight_plan_only_from_a_paired_device() -> Result<(), Box<dyn Error>> {
    let mut server = server()?;
    let frame = sample_telemetry_frame();
    let mut client = TcpStream::connect(server.local_tcp_addr().ok_or("no link")?)?;
    client.set_nonblocking(true)?;
    let mut controller = ConnextIngestor::new();
    for paired in [false, true] {
        if paired {
            pair(&mut server)?;
        }
        let mut sent = false;
        let mut taken = false;
        for tick in 0..20_u64 {
            taken |= server.step(tick * 20, &frame).is_some();
            let mut position = false;
            step_tcp_client(&mut client, &mut controller, tick * 20, &mut position)?;
            if controller.authenticated() && !sent {
                client.write_all(&controller.write_flight_plan(&sample_route())?)?;
                sent = true;
            }
            thread::sleep(Duration::from_millis(2));
        }
        assert!(sent);
        assert_eq!(taken, paired);
    }
    Ok(())
}

#[test]
fn the_link_lets_go_of_a_browser() -> Result<(), Box<dyn Error>> {
    let mut server = server()?;
    let mut client = TcpStream::connect(server.local_tcp_addr().ok_or("no link")?)?;
    client.write_all(b"POST / HTTP/1.1\r\n\r\n")?;
    for tick in 0..10_u64 {
        let _ = server.step(tick * 20, &sample_telemetry_frame());
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(server.client_count(), 0);
    Ok(())
}
