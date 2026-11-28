//! Kills a child writer mid-append and checks the reopened log.
//!
//! The child is this same test binary. It only enters the write loop when
//! `MESH_STORE_CRASH_CHILD` is set, so the parent process keeps running the
//! assertions. The filter passed to the child must stay equal to this test's
//! path or the child harness will not enter the loop.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use mesh_core::{Event, EventKey, EventType, StreamId};

use crate::EventStore;

const TEST_NAME: &str = "crash_test::committed_batches_survive_sigkill";
const BATCH_SIZE: usize = 16;
const STREAM: &str = "crash-stream";

#[test]
fn committed_batches_survive_sigkill() {
    if std::env::var_os("MESH_STORE_CRASH_CHILD").is_some() {
        let code = match crash_child() {
            Ok(()) => 0,
            Err(err) => {
                eprintln!("crash child failed: {err}");
                1
            }
        };
        std::process::exit(code);
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("events.db");
    let progress_path = dir.path().join("progress.log");
    let child_log_path = dir.path().join("child.log");
    fs::write(&progress_path, "").expect("progress file");

    let mut child = KillOnDrop(spawn_child(&db_path, &progress_path, &child_log_path));
    wait_for_commit(&progress_path, child.child(), &child_log_path);
    assert!(
        child.child().try_wait().expect("status").is_none(),
        "child exited before it could be killed\n{}",
        fs::read_to_string(&child_log_path).unwrap_or_default()
    );
    thread::sleep(Duration::from_millis(50));
    child.child().kill().expect("sigkill");
    let status = child.child().wait().expect("wait");
    assert_eq!(
        status.signal(),
        Some(9),
        "expected SIGKILL, status {status:?}, log:\n{}",
        fs::read_to_string(&child_log_path).unwrap_or_default()
    );

    let store = EventStore::open(&db_path).expect("reopen");
    assert!(store.integrity_ok().expect("integrity"), "integrity_check");
    let stream = StreamId::new(STREAM).expect("stream");
    let recorded = store.read_stream(&stream, 0).expect("read");
    assert!(
        !recorded.is_empty(),
        "child committed nothing\n{}",
        fs::read_to_string(&child_log_path).unwrap_or_default()
    );
    assert_eq!(
        recorded.len() % BATCH_SIZE,
        0,
        "partial batch survived, count {}",
        recorded.len()
    );
    let seqs: Vec<u64> = recorded.iter().map(|event| event.seq).collect();
    assert_eq!(seqs, (1..=recorded.len() as u64).collect::<Vec<_>>());
    for (offset, event) in recorded.iter().enumerate() {
        let batch = u64::try_from(offset / BATCH_SIZE).expect("batch");
        let index = offset % BATCH_SIZE;
        assert_eq!(event.stream_id.as_str(), STREAM);
        assert_eq!(event.key.as_str(), &event_key(batch, index));
        assert_eq!(event.payload, payload(batch, index));
        assert_eq!(event.seq, u64::try_from(offset).expect("offset") + 1);
    }

    let progress = fs::read_to_string(&progress_path).expect("progress");
    let logged = parse_progress(&progress);
    assert!(!logged.is_empty(), "progress file has no complete batch");
    for (batch, seqs) in logged {
        assert_eq!(seqs.len(), BATCH_SIZE, "logged batch {batch} is partial");
        for (index, seq) in seqs.iter().copied().enumerate() {
            let event = recorded
                .iter()
                .find(|event| event.seq == seq)
                .unwrap_or_else(|| panic!("committed seq {seq} missing after reopen"));
            assert_eq!(event.key.as_str(), event_key(batch, index));
            assert_eq!(event.payload, payload(batch, index));
        }
    }
}

fn crash_child() -> Result<(), Box<dyn std::error::Error>> {
    let db_path = std::env::var("MESH_STORE_CRASH_DB")?;
    let progress_path = std::env::var("MESH_STORE_CRASH_PROGRESS")?;
    let mut store = EventStore::open(db_path)?;
    let mut progress = OpenOptions::new().append(true).open(progress_path)?;
    let stream_id = StreamId::new(STREAM)?;
    let event_type = EventType::new("crash.appended")?;
    let mut batch = 0_u64;
    loop {
        let mut events = Vec::with_capacity(BATCH_SIZE);
        for index in 0..BATCH_SIZE {
            events.push(Event {
                stream_id: stream_id.clone(),
                key: EventKey::new(event_key(batch, index))?,
                event_type: event_type.clone(),
                payload: payload(batch, index),
            });
        }
        let seqs = store.append_batch(&events)?;
        writeln!(
            progress,
            "{batch} {}",
            seqs.iter()
                .map(|seq| seq.to_string())
                .collect::<Vec<_>>()
                .join(",")
        )?;
        progress.sync_all()?;
        batch += 1;
    }
}

fn spawn_child(db_path: &Path, progress_path: &Path, child_log_path: &Path) -> Child {
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(child_log_path)
        .expect("child log");
    let stderr = log.try_clone().expect("stderr");
    Command::new(std::env::current_exe().expect("test executable"))
        .arg("--exact")
        .arg(TEST_NAME)
        .env("MESH_STORE_CRASH_CHILD", "1")
        .env("MESH_STORE_CRASH_DB", db_path)
        .env("MESH_STORE_CRASH_PROGRESS", progress_path)
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(stderr))
        .spawn()
        .expect("spawn crash child")
}

fn wait_for_commit(progress_path: &Path, child: &mut Child, child_log_path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if progress_has_commit(progress_path) {
            return;
        }
        if let Some(status) = child.try_wait().expect("child status") {
            panic!(
                "child exited before committing: {status:?}\n{}",
                fs::read_to_string(child_log_path).unwrap_or_default()
            );
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "child produced no committed batch within 30s\n{}",
                fs::read_to_string(child_log_path).unwrap_or_default()
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn progress_has_commit(path: &Path) -> bool {
    match fs::read_to_string(path) {
        Ok(text) => text.contains('\n'),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => false,
        Err(err) => panic!("read progress file: {err}"),
    }
}

fn parse_progress(text: &str) -> Vec<(u64, Vec<u64>)> {
    let mut batches = Vec::new();
    for line in text.split_inclusive('\n') {
        let Some(line) = line.strip_suffix('\n') else {
            break;
        };
        if line.is_empty() {
            continue;
        }
        let (batch, seqs) = line.split_once(' ').expect("progress line");
        let seqs = seqs
            .split(',')
            .map(|seq| seq.parse::<u64>().expect("seq"))
            .collect();
        batches.push((batch.parse::<u64>().expect("batch"), seqs));
    }
    batches
}

fn event_key(batch: u64, index: usize) -> String {
    format!("batch-{batch}-event-{index}")
}

fn payload(batch: u64, index: usize) -> String {
    format!(r#"{{"batch":{batch},"i":{index}}}"#)
}

struct KillOnDrop(Child);

impl KillOnDrop {
    fn child(&mut self) -> &mut Child {
        &mut self.0
    }
}

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
