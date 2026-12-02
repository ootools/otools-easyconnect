//! Restricted macOS setup. No shell, arbitrary paths, or account credentials.
use crate::{
    ipc,
    plan::{Backend, Plan, Route, apply_transaction},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    net::Ipv4Addr,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{
            fs::{MetadataExt, OpenOptionsExt},
            net::UnixStream,
        },
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
fn command(bin: &str, args: &[&str], input: Option<&str>) -> Result<String> {
    ensure!(
        ["/sbin/route", "/sbin/ifconfig", "/usr/sbin/scutil"].contains(&bin),
        "command forbidden"
    );
    let mut c = Command::new(bin)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
        .env("LC_ALL", "C")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(input) = input {
        c.stdin.take().unwrap().write_all(input.as_bytes())?;
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = c.try_wait()? {
            ensure!(status.success(), "network command failed: {bin}");
            let mut out = String::new();
            c.stdout
                .take()
                .unwrap()
                .take(32768)
                .read_to_string(&mut out)?;
            return Ok(out);
        }
        if Instant::now() >= deadline {
            let _ = c.kill();
            let _ = c.wait();
            anyhow::bail!("network command timed out");
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}
pub fn utun() -> Result<(OwnedFd, String)> {
    unsafe {
        let fd = libc::socket(libc::PF_SYSTEM, libc::SOCK_DGRAM, libc::SYSPROTO_CONTROL);
        ensure!(fd >= 0, "cannot create utun socket");
        let owned = OwnedFd::from_raw_fd(fd);
        libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
        let mut info: libc::ctl_info = std::mem::zeroed();
        for (dst, src) in info.ctl_name.iter_mut().zip(b"com.apple.net.utun_control") {
            *dst = *src as _;
        }
        ensure!(
            libc::ioctl(fd, libc::CTLIOCGINFO, &mut info) == 0,
            "utun control unavailable"
        );
        let addr = libc::sockaddr_ctl {
            sc_len: std::mem::size_of::<libc::sockaddr_ctl>() as _,
            sc_family: libc::AF_SYSTEM as _,
            ss_sysaddr: libc::AF_SYS_CONTROL as _,
            sc_id: info.ctl_id,
            sc_unit: 0,
            sc_reserved: [0; 5],
        };
        ensure!(
            libc::connect(
                fd,
                (&addr as *const libc::sockaddr_ctl).cast(),
                std::mem::size_of_val(&addr) as _
            ) >= 0,
            "cannot connect utun"
        );
        let mut name = [0u8; 64];
        let mut len = name.len() as libc::socklen_t;
        ensure!(
            libc::getsockopt(
                fd,
                libc::SYSPROTO_CONTROL,
                libc::UTUN_OPT_IFNAME,
                name.as_mut_ptr().cast(),
                &mut len
            ) == 0,
            "cannot identify utun"
        );
        let name = std::ffi::CStr::from_ptr(name.as_ptr().cast())
            .to_str()?
            .to_owned();
        ensure!(
            name.starts_with("utun") && name[4..].bytes().all(|c| c.is_ascii_digit()),
            "invalid utun name"
        );
        Ok((owned, name))
    }
}
#[derive(Serialize, Deserialize)]
struct Journal {
    uid: u32,
    lease: String,
    interface: String,
    address: Ipv4Addr,
    owned: Vec<Route>,
}
struct Network {
    journal: Journal,
    path: PathBuf,
}
impl Network {
    fn save(&self) -> Result<()> {
        let tmp = self.path.with_extension("tmp");
        let _ = fs::remove_file(&tmp);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        serde_json::to_writer(&mut file, &self.journal)?;
        file.sync_all()?;
        fs::rename(tmp, &self.path)?;
        Ok(())
    }
    fn interface_owned(&self) -> bool {
        command("/sbin/ifconfig", &[&self.journal.interface], None).is_ok_and(|s| {
            s.lines().any(|line| {
                line.split_whitespace().take(2).collect::<Vec<_>>()
                    == ["inet", &self.journal.address.to_string()]
            })
        })
    }
    fn dns_key(&self) -> String {
        format!(
            "State:/Network/Service/net.lingyun.otools.easyconnect.{}/DNS",
            self.journal.lease
        )
    }
    fn dns(&self, plan: &Plan) -> Result<()> {
        if plan.domains.is_empty() {
            return self.clear_dns();
        }
        let key = self.dns_key();
        let script = format!(
            "d.init\nd.add ServerAddresses * {}\nd.add SupplementalMatchDomains * {}\nd.add SupplementalMatchOrders * 100\nd.add InterfaceName {}\nd.add OToolsLease {}\nset {key}\nquit\n",
            plan.dns
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" "),
            plan.domains.join(" "),
            self.journal.interface,
            self.journal.lease
        );
        command("/usr/sbin/scutil", &[], Some(&script))?;
        Ok(())
    }
    fn clear_dns(&self) -> Result<()> {
        let key = self.dns_key();
        let value = command(
            "/usr/sbin/scutil",
            &[],
            Some(&format!("show {key}\nquit\n")),
        )?;
        if value
            .lines()
            .any(|l| l.trim() == format!("OToolsLease : {}", self.journal.lease))
        {
            command(
                "/usr/sbin/scutil",
                &[],
                Some(&format!("remove {key}\nquit\n")),
            )?;
        }
        Ok(())
    }
    fn cleanup(&mut self) -> Result<()> {
        let mut first = self.clear_dns().err();
        for route in self.journal.owned.clone().iter().rev() {
            if let Err(e) = self.remove_if_owned(route) {
                first = Some(e);
            }
        }
        if let Some(e) = first {
            return Err(e);
        }
        let _ = fs::remove_file(&self.path);
        Ok(())
    }
    fn apply(&mut self, plan: &Plan) -> Result<()> {
        plan.validate()?;
        ensure!(plan.lease == self.journal.lease, "lease changed");
        let desired = plan.effective_routes()?;
        let adds: Vec<_> = desired
            .iter()
            .filter(|r| !self.journal.owned.contains(r))
            .cloned()
            .collect();
        apply_transaction(self, &adds)?;
        if let Err(e) = self.dns(plan) {
            for r in adds.iter().rev() {
                self.remove_if_owned(r)?;
            }
            return Err(e);
        }
        for r in self.journal.owned.clone() {
            if !desired.contains(&r) {
                self.remove_if_owned(&r)?;
            }
        }
        Ok(())
    }
}
impl Backend for Network {
    fn add(&mut self, r: &Route) -> Result<()> {
        ensure!(self.interface_owned(), "TUN identity changed");
        self.journal.owned.push(r.clone());
        self.save()?;
        if let Err(e) = command(
            "/sbin/route",
            &[
                "-n",
                "add",
                "-net",
                &r.cidr(),
                "-interface",
                &self.journal.interface,
            ],
            None,
        ) {
            self.journal.owned.retain(|v| v != r);
            self.save()?;
            return Err(e);
        }
        Ok(())
    }
    fn remove_if_owned(&mut self, r: &Route) -> Result<()> {
        if self.interface_owned() {
            let text = command("/sbin/route", &["-n", "get", "-net", &r.cidr()], None);
            if text.is_ok_and(|s| {
                s.lines()
                    .any(|l| l.trim() == format!("interface: {}", self.journal.interface))
            }) {
                command(
                    "/sbin/route",
                    &[
                        "-n",
                        "delete",
                        "-net",
                        &r.cidr(),
                        "-interface",
                        &self.journal.interface,
                    ],
                    None,
                )?;
            }
        }
        self.journal.owned.retain(|v| v != r);
        self.save()?;
        Ok(())
    }
}
fn recover(uid: u32) -> Result<()> {
    let prefix = format!("otools-easyconnect-{uid}-");
    for entry in fs::read_dir("/var/run")? {
        let path = entry?.path();
        let name = path.file_name().unwrap().to_string_lossy();
        if !name.starts_with(&prefix) || !name.ends_with(".json") {
            continue;
        }
        let metadata = fs::symlink_metadata(&path)?;
        ensure!(
            metadata.is_file() && metadata.uid() == 0 && metadata.mode() & 0o077 == 0,
            "unsafe recovery journal"
        );
        let bytes = fs::read(&path)?;
        ensure!(bytes.len() <= 1024 * 1024, "oversized recovery journal");
        let journal: Journal = serde_json::from_slice(&bytes)?;
        ensure!(
            journal.uid == uid
                && journal.lease.len() == 32
                && journal.lease.bytes().all(|c| c.is_ascii_hexdigit())
                && journal.interface.starts_with("utun")
                && journal.interface[4..].bytes().all(|c| c.is_ascii_digit()),
            "invalid recovery journal"
        );
        for r in &journal.owned {
            Route::parse(&r.cidr())?;
        }
        let mut network = Network { journal, path };
        network.cleanup()?;
    }
    Ok(())
}
pub fn run(socket: &Path, uid: u32) -> Result<()> {
    ensure!(
        unsafe { libc::geteuid() } == 0 && uid > 0,
        "authorized root helper required"
    );
    let parent = socket
        .parent()
        .ok_or_else(|| anyhow::anyhow!("invalid IPC path"))?;
    let meta = fs::symlink_metadata(parent)?;
    ensure!(
        meta.is_dir()
            && !meta.file_type().is_symlink()
            && meta.uid() == uid
            && meta.mode() & 0o077 == 0,
        "unprotected IPC directory"
    );
    let meta = fs::symlink_metadata(socket)?;
    ensure!(
        meta.uid() == uid && meta.mode() & 0o077 == 0,
        "unprotected IPC socket"
    );
    let mut control = UnixStream::connect(socket)?;
    ensure!(ipc::peer_uid(&control)? == uid, "IPC owner mismatch");
    control.set_read_timeout(Some(Duration::from_secs(8)))?;
    control.set_write_timeout(Some(Duration::from_secs(5)))?;
    let lock_path = format!("/var/run/otools-easyconnect-{uid}.lock");
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(lock_path)?;
    fs2::FileExt::try_lock_exclusive(&lock)?;
    recover(uid)?;
    let plan: Plan = ipc::read(&mut control)?;
    plan.validate()?;
    let (fd, interface) = utun()?;
    let seed = u16::from_str_radix(&plan.lease[..4], 16)?;
    let address = Ipv4Addr::new(198, 19, (seed >> 8) as u8, (seed as u8 & 0xfc) | 1);
    let peer = Ipv4Addr::from(u32::from(address) + 1);
    let mut network = Network {
        journal: Journal {
            uid,
            lease: plan.lease.clone(),
            interface: interface.clone(),
            address,
            owned: vec![],
        },
        path: PathBuf::from(format!(
            "/var/run/otools-easyconnect-{uid}-{}.json",
            plan.lease
        )),
    };
    network.save()?;
    let outcome = (|| -> Result<()> {
        command(
            "/sbin/ifconfig",
            &[
                &interface,
                "inet",
                &address.to_string(),
                &peer.to_string(),
                "netmask",
                "255.255.255.255",
                "mtu",
                "1400",
                "up",
            ],
            None,
        )?;
        ipc::write(&mut control, &json!({"interface":interface}))?;
        ipc::send_fd(&control, fd.as_raw_fd())?;
        let activate: Value = ipc::read(&mut control)?;
        ensure!(
            activate["op"] == "activate",
            "forwarder activation required"
        );
        network.apply(&plan)?;
        ipc::write(&mut control, &json!({"ok":true}))?;
        let mut active = plan.clone();
        loop {
            let msg: Value = ipc::read(&mut control)?;
            match msg["op"].as_str() {
                Some("ping") => {}
                Some("stop") => break,
                Some("update") => {
                    let new: Plan = serde_json::from_value(msg["plan"].clone())?;
                    let result = network.apply(&new);
                    if result.is_err() {
                        network.apply(&active)?;
                    } else {
                        active = new;
                    }
                    ipc::write(&mut control, &json!({"ok":result.is_ok()}))?;
                }
                _ => anyhow::bail!("unknown helper operation"),
            }
        }
        Ok(())
    })();
    let cleanup = network.cleanup();
    drop(fd);
    drop(lock);
    cleanup?;
    outcome
}
