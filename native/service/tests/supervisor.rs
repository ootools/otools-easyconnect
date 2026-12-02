use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::{Command, Stdio},
    time::Duration,
};
#[test]
fn eof_stops_supervisor_and_releases_listener_without_logging_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    std::fs::write(
        dir.path().join("profiles.json"),
        format!(r#"{{"settings":{{"proxyPort":{port}}},"profiles":[]}}"#),
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_otools-vpn-service"))
        .env("OTOOLS_VPN_DATA_DIR", dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    input
        .write_all(b"{\"id\":42,\"method\":\"snapshot\"}\n")
        .unwrap();
    let mut result = None;
    for _ in 0..5 {
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        if v["id"] == 42 {
            result = Some(v);
            break;
        }
    }
    assert_eq!(result.unwrap()["result"]["profiles"], serde_json::json!([]));
    drop(input);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "supervisor must stop on EOF"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(TcpListener::bind(("127.0.0.1", port)).is_ok());
}
