#[cfg(target_os = "macos")]
#[test]
fn validates_peer_uid_and_transfers_owned_file_descriptor() {
    use otools_vpn_helper::ipc;
    use std::io::{Read, Write};
    use std::os::{fd::AsRawFd, unix::net::UnixStream};
    let (a, b) = UnixStream::pair().unwrap();
    assert_eq!(ipc::peer_uid(&a).unwrap(), unsafe { libc::getuid() });
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(b"fd-test").unwrap();
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::Start(0)).unwrap();
    ipc::send_fd(&a, file.as_raw_fd()).unwrap();
    let received = ipc::receive_fd(&b).unwrap();
    let mut file = std::fs::File::from(received);
    let mut value = String::new();
    file.read_to_string(&mut value).unwrap();
    assert_eq!(value, "fd-test");
}
