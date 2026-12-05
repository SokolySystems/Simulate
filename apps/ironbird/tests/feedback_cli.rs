//! Integration test for `--feedback-json` CLI parsing.

#[test]
fn parse_args_accepts_ace_bridge_with_feedback_json() {
    let args = ironbird::cli::parse_args([
        "--mode",
        "ace-bridge",
        "--ace-vehicle",
        "vehicle.json",
        "--package-dir",
        "pkg",
        "--feedback-json",
        "/tmp/fb.json",
    ])
    .unwrap();
    assert_eq!(args.mode, ironbird::cli::CliMode::AceBridge);
    assert_eq!(
        args.feedback_json.as_deref(),
        Some(std::path::Path::new("/tmp/fb.json"))
    );
}
