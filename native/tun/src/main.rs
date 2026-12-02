#[cfg(target_os = "macos")]
include!("main_macos.rs");
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("TUN forwarding is not implemented on this platform; SOCKS5 mode remains available.");
    std::process::exit(2);
}
#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn args_never_configure_system_network() {
        let a = super::args(17890, "10.0.0.53".parse().unwrap(), 3).unwrap();
        assert!(!a.setup);
        assert!(!a.ipv6_enabled);
        assert_eq!(a.tun_fd, Some(3));
        assert_eq!(a.close_fd_on_drop, Some(true));
    }
}
