use std::path::Path;

use sim3x_avionics::demo::Flier;

use super::*;

fn lines(folder: &Path, file: &str) -> Vec<String> {
    let text = std::fs::read_to_string(folder.join(file)).unwrap();
    text.lines().map(str::to_owned).collect()
}

fn files(folder: &Path) -> usize {
    std::fs::read_dir(folder).unwrap().count()
}

#[test]
fn a_row_is_written_every_second_under_the_names_of_the_values() {
    let folder = tempfile::tempdir().unwrap();
    let mut log = DataLog::new(folder.path().to_owned());
    let mut flier = Flier::touring();
    for _ in 0..300 {
        flier.fly(0.1);
        log.step_blocking(&flier.suite).unwrap();
    }
    let written = lines(folder.path(), "log_0001.csv");
    assert!(
        (29..=32).contains(&written.len()),
        "{} lines in 30 s",
        written.len()
    );
    assert_eq!(written[0], flier.suite.log_row().header());
    let values = written[0].split(',').count();
    assert!(written.iter().all(|line| line.split(',').count() == values));
}

#[test]
fn power_that_comes_on_again_begins_another_file() {
    let folder = tempfile::tempdir().unwrap();
    let mut log = DataLog::new(folder.path().to_owned());
    for _ in 0..2 {
        let mut flier = Flier::touring();
        flier.fly(3.0);
        log.step_blocking(&flier.suite).unwrap();
        flier.fly(3.0);
        log.step_blocking(&flier.suite).unwrap();
    }
    assert_eq!(files(folder.path()), 2);
    assert_eq!(lines(folder.path(), "log_0002.csv").len(), 3);
    // What an earlier run has written is left alone.
    let mut later = DataLog::new(folder.path().to_owned());
    later.step_blocking(&Flier::touring().suite).unwrap();
    assert_eq!(files(folder.path()), 3);
}

#[test]
fn a_folder_that_is_full_or_gone_is_reported() {
    let folder = tempfile::tempdir().unwrap();
    for number in 1..=FILES {
        std::fs::write(folder.path().join(format!("log_{number:04}.csv")), "").unwrap();
    }
    let suite = Flier::touring().suite;
    let mut full = DataLog::new(folder.path().to_owned());
    assert!(matches!(
        full.step_blocking(&suite),
        Err(DataLogError::Full(_))
    ));
    let mut gone = DataLog::new(folder.path().join("nowhere"));
    assert!(matches!(
        gone.step_blocking(&suite),
        Err(DataLogError::Begin { .. })
    ));
}
