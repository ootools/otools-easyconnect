use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{
    io::{BufRead, Read, Write},
    net::{IpAddr},
};
fn args(port: u16, dns: IpAddr, fd: i32) -> Result<tun2proxy::Args> {
    ensure!(port >= 1024, "invalid proxy port");
    let mut args = tun2proxy::Args::default();
    args.proxy =
        tun2proxy::ProxyParameters::try_from(format!("socks5://127.0.0.1:{port}").as_str())
            .map_err(|_| anyhow::anyhow!("invalid proxy"))?;
    args.setup = false;
    args.tun_fd = Some(fd);
    args.close_fd_on_drop = Some(true);
    args.ipv6_enabled = false;
    args.dns = tun2proxy::ArgDns::OverTcp;
    args.dns_addr = dns;
    args.mtu = 1400;
    Ok(args)
}
fn run() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--self-check") {
        let a = args(17890, "10.0.0.53".parse()?, 3)?;
        ensure!(
            !a.setup && !a.ipv6_enabled,
            "unsafe forwarding configuration"
        );
        println!(
            "{}",
            json!({"ok":true,"setup":false,"tcp":true,"udp":false,"dns":"over-tcp"})
        );
        return Ok(());
    }
    ensure!(
        unsafe { libc::geteuid() } != 0,
        "forwarder must be unprivileged"
    );
    let mut line = String::new();
    std::io::stdin().lock().take(8193).read_line(&mut line)?;
    ensure!(line.len() <= 8192, "invalid forwarding configuration");
    let value: Value = serde_json::from_str(&line)?;
    let port = u16::try_from(
        value["port"]
            .as_u64()
            .ok_or_else(|| anyhow::anyhow!("port required"))?,
    )?;
    let dns: IpAddr = value["dns"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("DNS required"))?
        .parse()?;
    ensure!(
        dns.is_ipv4() && !dns.is_unspecified() && !dns.is_loopback(),
        "VPN DNS required"
    );
    #[cfg(target_os = "macos")]
    unsafe {
        let mut name = [0u8; 64];
        let mut len = name.len() as libc::socklen_t;
        ensure!(
            libc::getsockopt(
                3,
                libc::SYSPROTO_CONTROL,
                libc::UTUN_OPT_IFNAME,
                name.as_mut_ptr().cast(),
                &mut len
            ) == 0,
            "valid utun fd required"
        );
        let actual = std::ffi::CStr::from_ptr(name.as_ptr().cast()).to_str()?;
        ensure!(
            value["interface"].as_str() == Some(actual),
            "utun identity mismatch"
        );
    }
    let args = args(port, dns, 3)?;
    let token = tun2proxy::CancellationToken::new();
    let stop = token.clone();
    std::thread::spawn(move || {
        let mut buf = [0; 64];
        while let Ok(n) = std::io::stdin().read(&mut buf) {
            if n == 0 {
                break;
            }
        }
        stop.cancel();
    });
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        let shutdown = token.clone();
        tokio::spawn(async move {
            let _ = tokio::signal::ctrl_c().await;
            shutdown.cancel();
        });
        println!("{}", json!({"ready":true}));
        std::io::stdout().flush()?;
        tun2proxy::general_run_async(args, 1400, true, token).await?;
        Ok(())
    })
}
fn main() {
    if run().is_err() {
        eprintln!("TUN forwarding stopped");
        std::process::exit(1);
    }
}
#[cfg(test)]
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
