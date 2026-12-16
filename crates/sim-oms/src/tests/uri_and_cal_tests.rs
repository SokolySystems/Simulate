use sim_spacetime::{SimInstant, TickSpan};

use crate::{
    CalEnvelope, CalQos, CalTopic, CalTransport, DeterministicCalBus, ElementId, EntityId,
    MissionId, OmsMessage, OmsUri, OmsUriScheme, ProductMetadata, Task,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn oms_uri_parses_all_schemes_and_rejects_http_queries_and_fragments() -> TestResult {
    let http = OmsUri::parse("https://10.0.0.5:8443/products/frame_01.nitf")?;
    assert_eq!(http.scheme(), OmsUriScheme::Https);
    assert_eq!(http.port(), Some(8443));

    let rdma = OmsUri::parse("rdma://192.168.10.2:4096:65536/rx_ring")?;
    assert_eq!(rdma.scheme(), OmsUriScheme::Rdma);
    assert_eq!(rdma.rdma_region(), Some((4096, 65536)));

    assert!(OmsUri::parse("udp://239.1.2.3:50001/iq").is_ok());
    assert!(OmsUri::parse("tcp://127.0.0.1:9000/").is_ok());
    assert!(OmsUri::parse("http://10.0.0.5/item?token=abc").is_err());
    assert!(OmsUri::parse("https://10.0.0.5/item#frag").is_err());
    assert!(OmsUri::parse("rdma://192.168.10.2:4096:0/rx_ring").is_err());
    assert!(OmsUri::parse("mqtt://broker:1883/topic").is_err());
    Ok(())
}

#[test]
fn cal_bus_fork_best_effort_drop_and_epoch_discard() -> TestResult {
    let mut parent = DeterministicCalBus::new();
    let t0 = SimInstant::START;
    let t1 = t0.advanced(TickSpan::SECOND);
    let uri = OmsUri::parse("https://mission.local/tile/1")?;

    parent.publish(CalEnvelope {
        seq: 0,
        epoch: 0,
        topic: CalTopic(String::from("uci.ProductMetadata")),
        source: ElementId(String::from("sar-1")),
        sent_at: t0,
        deliver_at: t1,
        qos: CalQos::BestEffortLatest { depth: 1 },
        payload: OmsMessage::ProductMetadata(ProductMetadata {
            product_id: String::from("p1"),
            mission_id: MissionId(String::from("m1")),
            mime_type: String::from("image/nitf"),
            uri,
        }),
    });

    let snap = parent.snapshot();
    let mut branch_a = DeterministicCalBus::fork(&snap);
    let mut branch_b = DeterministicCalBus::fork(&snap);
    assert_eq!(branch_a.state_digest(), branch_b.state_digest());

    // Branch A publishes a newer BestEffortLatest sample on same topic.
    branch_a.publish(CalEnvelope {
        seq: 0,
        epoch: 0,
        topic: CalTopic(String::from("uci.ProductMetadata")),
        source: ElementId(String::from("sar-1")),
        sent_at: t0,
        deliver_at: t1,
        qos: CalQos::BestEffortLatest { depth: 1 },
        payload: OmsMessage::Task(Task {
            task_id: String::from("t2"),
            assignee: ElementId(String::from("sar-1")),
            task_kind: String::from("SAR_SPOT"),
            priority: 5,
        }),
    });
    let drained = branch_a.drain_due(t1);
    assert_eq!(drained.len(), 1);
    assert_eq!(branch_a.stats().superseded_drops, 1);

    // Branch B advances epoch before delivery -> queued item must be discarded.
    branch_b.advance_epoch();
    assert_eq!(branch_b.timeline_epoch(), 1);
    assert_eq!(branch_b.stats().stale_epoch_discards, 1);
    assert!(branch_b.drain_due(t1).is_empty());

    // Keep unused import check clean with EntityId usage.
    let _eid = EntityId(String::from("blue-1"));
    Ok(())
}
