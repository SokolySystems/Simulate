//! Hosts and stations over real connections on this machine.

use std::io::Write as _;
use std::net::{Ipv4Addr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::search::neighbours;
use crate::wire::{self, Hello, Kind, TO_HOST};
use crate::{Heard, Host, LinkError, Protocol, Station, search};

/// Far longer than anything here takes.
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
struct Clock {
    seconds: u32,
    label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum Turn {
    Forward(u8),
    Hold,
}

type ClockStation = Station<Clock, Turn>;

const CLOCK: Protocol = Protocol::new("clock", 3);

fn host() -> Host<Turn> {
    Host::listen("127.0.0.1:0".parse().unwrap(), "a clock", CLOCK).unwrap()
}

fn station(host: &Host<Turn>) -> ClockStation {
    let station = Station::connect_blocking(host.address(), CLOCK, PATIENCE).unwrap();
    assert!(matches!(
        host.next_blocking(PATIENCE),
        Some(Heard::Joined(_))
    ));
    station
}

fn at(seconds: u32) -> Clock {
    Clock {
        seconds,
        label: "noon".to_owned(),
    }
}

#[test]
fn what_the_host_shows_arrives_and_what_the_crew_does_comes_back() {
    let host = host();
    let station = station(&host);
    assert_eq!(station.host(), "a clock");
    host.publish(&at(7)).unwrap();
    assert_eq!(station.latest_blocking(PATIENCE), Some(at(7)));
    assert_eq!(station.latest(), None, "each state is shown once");
    station.send(&Turn::Forward(3)).unwrap();
    station.send(&Turn::Hold).unwrap();
    for expected in [Turn::Forward(3), Turn::Hold] {
        assert!(
            matches!(host.next_blocking(PATIENCE), Some(Heard::Action(_, turn)) if turn == expected)
        );
    }
}

#[test]
fn a_station_that_leaves_is_said_to_have_left_and_the_others_go_on() {
    let host = host();
    let (first, second) = (station(&host), station(&host));
    assert_eq!(host.stations(), 2);
    drop(first);
    assert_eq!(host.next_blocking(PATIENCE), Some(Heard::Left(1)));
    assert_eq!(host.stations(), 1);
    host.publish(&at(1)).unwrap();
    assert_eq!(second.latest_blocking(PATIENCE), Some(at(1)));
}

#[test]
fn a_station_knows_when_the_host_is_gone() {
    let host = host();
    let station = station(&host);
    assert!(station.ended().is_none());
    drop(host);
    assert_eq!(station.latest_blocking(PATIENCE), None);
    assert!(station.ended().is_some());
    let address = station.address();
    let again = ClockStation::connect_blocking(address, CLOCK, Duration::from_millis(500));
    assert!(matches!(again, Err(LinkError::Connect { .. })));
}

#[test]
fn a_slow_station_gets_the_newest_state_and_no_queue_of_old_ones() {
    let host = host();
    let station = station(&host);
    for seconds in 0..=5_000 {
        host.publish(&at(seconds)).unwrap();
    }
    let mut shown = 0_u32;
    let mut last = None;
    while last != Some(at(5_000)) {
        last = station.latest_blocking(PATIENCE);
        assert!(last.is_some());
        shown = shown.wrapping_add(1);
    }
    assert!(shown <= 5_001);
    assert_eq!(station.latest(), None);
}

#[test]
fn ends_of_different_versions_or_panels_do_not_talk() {
    let host = host();
    let connect = |other| ClockStation::connect_blocking(host.address(), other, PATIENCE);
    let older = connect(Protocol::new("clock", 2));
    let other_version = LinkError::OtherVersion { own: 2, other: 3 };
    assert_eq!(older.unwrap_err().to_string(), other_version.to_string());
    let sextant = connect(Protocol::new("sextant", 3));
    assert!(matches!(sextant, Err(LinkError::OtherPanel { panel }) if panel == "clock"));

    // The host turns away one that would go on all the same.
    let mut liar = TcpStream::connect(host.address()).unwrap();
    let hello = Hello::new(Some(Protocol::new("clock", 2).spoken()));
    wire::write_value(&mut liar, Kind::Hello, &hello).unwrap();
    assert!(wire::read(&mut liar, TO_HOST).is_ok(), "the welcome");
    assert!(wire::read(&mut liar, TO_HOST).is_err(), "it is cut off");
    assert_eq!(host.stations(), 0);
}

fn written(folder: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = folder.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn fetch(host: &Host<Turn>, folder: &Path, names: &[&str]) -> (ClockStation, u64) {
    let station = station(host);
    let names = names.iter().map(|name| (*name).to_owned()).collect();
    station.fetch(folder.to_owned(), names).unwrap();
    // States go on while files are sent; each is a chance to look how far they are.
    let mut seconds = 0;
    while !station.fetched().complete {
        host.publish(&at(seconds)).unwrap();
        assert!(station.latest_blocking(PATIENCE).is_some());
        seconds = seconds.wrapping_add(1);
    }
    let of = station.fetched().of;
    (station, of)
}

#[test]
fn files_are_fetched_once_and_again_when_they_change() {
    let (there, here) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let long: Vec<u8> = (0..700_000_u32).map(|n| (n % 251) as u8).collect();
    let paths = [
        written(there.path(), "airspace.bin", &long),
        written(there.path(), "secret.txt", b"not asked for"),
        written(there.path(), "points.bin", b"KDOV"),
        there.path().join("missing.bin"),
    ];
    let host = host();
    host.offer(&paths);
    let names = ["airspace.bin", "points.bin", "missing.bin"];
    let (first, of) = fetch(&host, here.path(), &names);
    assert_eq!(of, 700_004);
    drop(first);
    assert!(matches!(host.next_blocking(PATIENCE), Some(Heard::Left(_))));
    let read = |name: &str| std::fs::read(here.path().join(name)).unwrap();
    assert_eq!(read("airspace.bin"), long);
    assert_eq!(read("points.bin"), b"KDOV");
    assert!(!here.path().join("secret.txt").exists());

    // What was kept is not sent again, so a mark made in it stays.
    let kept = written(here.path(), "airspace.bin", &vec![9; 700_000]);
    written(there.path(), "points.bin", b"KPHL and KILG");
    host.offer(&paths);
    let (_second, of) = fetch(&host, here.path(), &names);
    assert_eq!(of, 700_013);
    assert_eq!(std::fs::read(kept).unwrap(), vec![9; 700_000]);
    assert_eq!(read("points.bin"), b"KPHL and KILG");
}

#[test]
fn a_stranger_and_a_message_too_long_are_shown_out() {
    let host = host();
    let mut stranger = TcpStream::connect(host.address()).unwrap();
    stranger.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
    assert!(wire::read(&mut stranger, TO_HOST).is_err(), "it is cut off");

    let mut liar = TcpStream::connect(host.address()).unwrap();
    wire::write_value(&mut liar, Kind::Hello, &Hello::new(Some(CLOCK.spoken()))).unwrap();
    assert!(matches!(
        host.next_blocking(PATIENCE),
        Some(Heard::Joined(_))
    ));
    liar.write_all(&u32::MAX.to_le_bytes()).unwrap();
    liar.write_all(&[Kind::Action as u8]).unwrap();
    assert!(matches!(host.next_blocking(PATIENCE), Some(Heard::Left(_))));
}

#[test]
fn searching_finds_the_host_on_this_machine() {
    let host = host();
    let found = search(host.address().port());
    let here = found.recv_timeout(PATIENCE).unwrap();
    assert_eq!(here.address, host.address());
    assert_eq!(
        (here.name.as_str(), here.panel.as_str()),
        ("a clock", "clock")
    );
    assert!(here.speaks(CLOCK) && !here.speaks(Protocol::new("clock", 2)));
    assert_eq!(host.stations(), 0, "looking is not joining");
}

#[test]
fn only_a_private_network_is_searched_and_the_nearest_first() {
    let own = Ipv4Addr::new(192, 168, 1, 40);
    let near = neighbours(own);
    assert_eq!(near.len(), 253);
    assert!(!near.contains(&own));
    assert!(
        near.first()
            .is_some_and(|ip| ip.octets()[3].abs_diff(40) == 1)
    );
    assert!(neighbours(Ipv4Addr::new(8, 8, 8, 8)).is_empty());
}
