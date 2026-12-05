use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::{Command, Stdio},
    time::Duration,
};

fn next_response(output: &mut BufReader<std::process::ChildStdout>, id: i64) -> serde_json::Value {
    loop {
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        if value["id"] == id {
            return value;
        }
    }
}

#[test]
fn eof_stops_supervisor_and_releases_configured_listener_without_profiles_json() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let mut child = Command::new(env!("CARGO_BIN_EXE_otools-vpn-service"))
        .env("OTOOLS_VPN_DATA_DIR", dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    writeln!(
        input,
        "{{\"id\":1,\"method\":\"config.apply\",\"params\":{{\"profiles\":[],\"settings\":{{\"proxyPort\":{port},\"theme\":\"system\",\"language\":\"zh-CN\"}}}}}}"
    )
    .unwrap();
    assert_eq!(next_response(&mut output, 1)["result"]["accepted"], true);
    writeln!(input, "{{\"id\":42,\"method\":\"snapshot\"}}").unwrap();
    let snapshot = next_response(&mut output, 42);
    assert_eq!(snapshot["result"]["profiles"], serde_json::json!([]));
    assert_eq!(
        snapshot["result"]["proxyAddress"],
        format!("127.0.0.1:{port}")
    );
    let next_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let next_port = next_listener.local_addr().unwrap().port();
    drop(next_listener);
    writeln!(
        input,
        "{{\"id\":2,\"method\":\"settings.save\",\"params\":{{\"settings\":{{\"proxyPort\":{next_port},\"theme\":\"system\",\"language\":\"zh-CN\"}}}}}}"
    )
    .unwrap();
    assert_eq!(next_response(&mut output, 2)["result"]["accepted"], true);
    writeln!(input, "{{\"id\":43,\"method\":\"snapshot\"}}").unwrap();
    let changed = next_response(&mut output, 43);
    assert_eq!(
        changed["result"]["proxyAddress"],
        format!("127.0.0.1:{next_port}")
    );
    assert!(!dir.path().join("profiles.json").exists());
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
