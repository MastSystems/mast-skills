//! serve-daemon R9 idle-lifecycle tests.
//!
//! RED-first per TDD: `Config::idle_timeout` and the idle/root watchdog
//! do not exist yet — these tests fail to compile, then pass once the
//! daemon learns to exit on its own.
//!
//! * `success.idle_exit` — a daemon with `--idle-timeout 1` and no
//!   traffic exits by itself and removes its socket file.
//! * `root_watchdog` / `success.orphan_prevented` — deleting the root
//!   directory causes self-exit even with no idle timeout.
//! * `activity_refresh` — a served request resets the idle clock.

use std::io::{Read, Write as IoWrite};
use std::sync::mpsc;
use std::time::Duration;

use mast_lang_testutil::{write_file, TempProject};

const MINIMAL_SPEC: &str = "spec: a\ntitle: A\nstatus: pending\nversion: 1\n";

fn spawn_daemon(config: mast_serve::Config) -> mpsc::Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let res = mast_serve::run(config).map_err(|e| e.to_string());
        let _ = tx.send(res);
    });
    rx
}

fn wait_for_socket(path: &str, timeout: Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < deadline {
        if std::path::Path::new(path).exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    false
}

fn socket_config(proj: &TempProject, idle: Option<Duration>) -> (mast_serve::Config, String) {
    std::fs::create_dir_all(format!("{}/.mast", proj.path)).expect("mkdir .mast");
    let sock = format!("{}/.mast/daemon.sock", proj.path);
    let mut config = mast_serve::Config::new();
    config.root = proj.path.clone();
    config.socket = Some(sock.clone());
    config.idle_timeout = idle;
    (config, sock)
}

/// R9 `success.idle_exit`: idle daemon self-exits within 3 seconds of
/// its 1-second TTL elapsing, returns the success path, and removes
/// its socket file.
#[test]
fn r9_idle_exit_removes_socket_and_returns_ok() {
    let proj = TempProject::new();
    write_file(&proj.path, "a.mspec", MINIMAL_SPEC);
    let (config, sock) = socket_config(&proj, Some(Duration::from_secs(1)));

    let rx = spawn_daemon(config);
    assert!(
        wait_for_socket(&sock, Duration::from_secs(5)),
        "daemon never bound its socket"
    );

    let res = rx
        .recv_timeout(Duration::from_secs(3))
        .expect("daemon did not self-exit on idle within the success.idle_exit envelope");
    assert!(res.is_ok(), "idle exit must be the success path: {res:?}");
    assert!(
        !std::path::Path::new(&sock).exists(),
        "socket file must be removed on idle exit (R9 clean_exit)"
    );
}

/// R9 `root_watchdog` + `success.orphan_prevented`: with NO idle
/// timeout configured, deleting the daemon's root still causes
/// self-exit — no orphaned `mast serve` process survives its tree.
#[test]
fn r9_root_deletion_causes_self_exit() {
    let proj = TempProject::new();
    write_file(&proj.path, "a.mspec", MINIMAL_SPEC);
    let (config, sock) = socket_config(&proj, None);

    let rx = spawn_daemon(config);
    assert!(
        wait_for_socket(&sock, Duration::from_secs(5)),
        "daemon never bound its socket"
    );

    std::fs::remove_dir_all(&proj.path).expect("delete daemon root");

    let res = rx
        .recv_timeout(Duration::from_secs(3))
        .expect("daemon did not self-exit after its root was deleted");
    assert!(
        res.is_ok(),
        "root-watchdog exit must be the success path: {res:?}"
    );
}

/// R9 `activity_refresh`: a request served inside the idle window
/// resets the clock — the daemon outlives its original deadline, then
/// exits once traffic stops.
#[test]
fn r9_request_resets_idle_clock() {
    let proj = TempProject::new();
    write_file(&proj.path, "a.mspec", MINIMAL_SPEC);
    let (config, sock) = socket_config(&proj, Some(Duration::from_secs(2)));

    let rx = spawn_daemon(config);
    assert!(
        wait_for_socket(&sock, Duration::from_secs(5)),
        "daemon never bound its socket"
    );

    // t≈1.0s: one request, refreshing the idle clock (new deadline ≈ t+3.0s).
    std::thread::sleep(Duration::from_secs(1));
    let mut stream =
        std::os::unix::net::UnixStream::connect(&sock).expect("connect to daemon socket");
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .expect("write request");
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf); // response content irrelevant; serving it is the refresh

    // Without the refresh the daemon dies around t≈2.0-2.3s. Alive
    // through t≈2.5s proves the request reset the clock.
    assert!(
        rx.recv_timeout(Duration::from_millis(1500)).is_err(),
        "daemon exited at its ORIGINAL deadline — request did not refresh the idle clock"
    );

    // And it still honors the (refreshed) timeout once traffic stops.
    let res = rx
        .recv_timeout(Duration::from_secs(4))
        .expect("daemon did not self-exit after the refreshed idle window");
    assert!(
        res.is_ok(),
        "refreshed idle exit must be the success path: {res:?}"
    );
}
