use ec_compat::engine::sms::{self, LoginState};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
struct Gateway {
    url: String,
    pin: String,
    seen: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Gateway {
    fn start() -> Self {
        let certified = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let der = certified.cert.der().clone();
        let pin = hex::encode(Sha256::digest(der.as_ref()));
        let key =
            rustls::pki_types::PrivatePkcs8KeyDer::from(certified.signing_key.serialize_der());
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![der], key.into())
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(Mutex::new(vec![]));
        let seen2 = seen.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let thread = thread::spawn(move || {
            let config = Arc::new(config);
            while !stop2.load(Ordering::Relaxed) {
                let (socket, _) = match listener.accept() {
                    Ok(v) => v,
                    Err(_) => {
                        thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                };
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let conn = rustls::ServerConnection::new(config.clone()).unwrap();
                let mut stream = rustls::StreamOwned::new(conn, socket);
                let mut data = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => data.extend_from_slice(&buf[..n]),
                    };
                    if let Some(end) = data.windows(4).position(|v| v == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&data[..end]);
                        let len = head
                            .lines()
                            .find_map(|s| {
                                s.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if data.len() >= end + 4 + len {
                            break;
                        }
                    }
                }
                let request = String::from_utf8_lossy(&data).to_string();
                if request.is_empty() {
                    continue;
                }
                let path = request
                    .lines()
                    .next()
                    .unwrap()
                    .split_whitespace()
                    .nth(1)
                    .unwrap()
                    .to_owned();
                seen2.lock().unwrap().push(request.clone());
                let mut cookie = "";
                let body = if path.starts_with("/public/psw_config") {
                    format!(
                        "<Auth><RSA_ENCRYPT_KEY>{}</RSA_ENCRYPT_KEY><RSA_ENCRYPT_EXP>65537</RSA_ENCRYPT_EXP><CSRF_RAND_CODE>nonce</CSRF_RAND_CODE><MID_ATK_CHECK>0</MID_ATK_CHECK></Auth>",
                        "f".repeat(512)
                    )
                } else if path.starts_with("/por/login_auth") {
                    cookie = "Set-Cookie: TWFID=aaaaaaaaaaaaaaaa; Path=/por; Secure\r\n";
                    "<Auth><ErrorCode>2</ErrorCode><NextService>auth/psw</NextService></Auth>"
                        .into()
                } else if path.starts_with("/por/login_psw") {
                    "<Auth><Result>1</Result><NextAuth>2</NextAuth></Auth>".into()
                } else if path.starts_with("/por/login_sms1") {
                    assert!(
                        request.contains("TWFID=aaaaaaaaaaaaaaaa"),
                        "SMS must reuse pending cookie"
                    );
                    if request.contains("svpn_inputsms=001234") {
                        cookie = "Set-Cookie: TWFID=bbbbbbbbbbbbbbbb; Path=/por; Secure\r\n";
                        "<Auth><Result>1</Result><NextAuth>0</NextAuth></Auth>".into()
                    } else {
                        "<Auth><ErrorCode>0</ErrorCode><NextService>auth/sms</NextService></Auth>"
                            .into()
                    }
                } else if path.starts_with("/por/login_sms") {
                    "<Auth><USER_PHONE>13812345678</USER_PHONE><SmsSendInterval>30</SmsSendInterval></Auth>".into()
                } else if path.starts_with("/por/post_sms") {
                    "<Auth><Result>1</Result><SmsSendInterval>30</SmsSendInterval></Auth>".into()
                } else if path.starts_with("/por/conf") {
                    assert!(request.contains("TWFID=bbbbbbbbbbbbbbbb"));
                    "<Conf><L3VPN iptunDns=\"10.0.0.53\" /></Conf>".into()
                } else {
                    "<Auth><Result>1</Result></Auth>".into()
                };
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\n{cookie}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
                let _ = stream.flush();
            }
        });
        Self {
            url: format!("https://localhost:{port}"),
            pin,
            seen,
            stop,
            thread: Some(thread),
        }
    }
    fn config(&self) -> serde_json::Value {
        json!({"base_url":self.url,"timeout_seconds":3,"tls":{"leaf_sha256":self.pin},"endpoints":{"discovery":"/por/login_auth.csp","password_config":"/public/psw_config","password_login":"/por/login_psw.csp","session_config":"/por/conf.csp","resource_list":"/por/rclist.csp","logout":"/por/logout.csp"}})
    }
}
impl Drop for Gateway {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
    }
}
#[test]
fn real_https_sms_retains_cookies_and_leading_zero() {
    let server = Gateway::start();
    let LoginState::Sms(mut pending) =
        sms::begin(&server.config(), "test-user", "test-password").unwrap()
    else {
        panic!("must require SMS")
    };
    let info = pending.information().unwrap();
    assert_eq!(info.masked_phone.as_deref(), Some("138****5678"));
    assert!(!info.sent);
    assert!(pending.resend().unwrap().sent);
    assert!(pending.submit("999999").is_err());
    let authenticated = pending.submit("001234").unwrap();
    assert_eq!(authenticated.dns_servers()[0].to_string(), "10.0.0.53");
    authenticated.logout().unwrap();
    let seen = server.seen.lock().unwrap();
    assert_eq!(
        seen.iter()
            .filter(|s| s.starts_with("POST /por/login_psw"))
            .count(),
        1
    );
    assert_eq!(
        seen.iter()
            .filter(|s| s.starts_with("POST /por/post_sms"))
            .count(),
        1
    );
}
#[test]
fn cancelling_pending_sms_logs_out_that_cookie_only() {
    let server = Gateway::start();
    let LoginState::Sms(pending) =
        sms::begin(&server.config(), "test-user", "test-password").unwrap()
    else {
        panic!()
    };
    drop(pending);
    assert!(
        server
            .seen
            .lock()
            .unwrap()
            .iter()
            .any(|s| s.contains("GET /por/logout.csp") && s.contains("TWFID=aaaaaaaaaaaaaaaa"))
    );
}
