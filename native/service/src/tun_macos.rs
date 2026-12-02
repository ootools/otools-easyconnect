use anyhow::{Result, ensure};
use otools_vpn_helper::{ipc, plan::Plan};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
            process::CommandExt,
        },
    },
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    time::{Duration, Instant},
};
pub struct Tun {
    control: UnixStream,
    child: Child,
    _input: ChildStdin,
    _directory: tempfile::TempDir,
    pub interface: String,
    pub plan: Plan,
}
fn sibling(kind: &str) -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let name = exe.file_name().unwrap().to_string_lossy();
    let name = if name.contains("vpn-service") {
        name.replace("vpn-service", &format!("vpn-{kind}"))
    } else {
        format!("otools-vpn-{kind}")
    };
    let path = exe.with_file_name(name);
    ensure!(path.is_file(), "缺少 TUN {kind}，请重新构建原生组件");
    Ok(path.canonicalize()?)
}
fn quote_shell(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
fn quote_apple(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}
impl Tun {
    pub fn enable(plan: Plan, port: u16) -> Result<Self> {
        plan.validate()?;
        let helper = sibling("helper")?;
        let forwarder = sibling("tun")?;
        let directory = tempfile::Builder::new().prefix("otools-vpn-").tempdir()?;
        std::fs::set_permissions(directory.path(), std::fs::Permissions::from_mode(0o700))?;
        let socket = directory.path().join("control.sock");
        let listener = UnixListener::bind(&socket)?;
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        let shell = format!(
            "{} --socket {} --uid {} >/dev/null 2>&1 &",
            quote_shell(
                helper
                    .to_str()
                    .ok_or_else(|| anyhow::anyhow!("helper 路径无效"))?
            ),
            quote_shell(socket.to_str().unwrap()),
            unsafe { libc::getuid() }
        );
        let script = format!(
            "do shell script {} with administrator privileges with prompt {}",
            quote_apple(&shell),
            quote_apple("OTools EasyConnect 需要创建 TUN 并配置资源路由。VPN 密码不会交给此助手。")
        );
        let mut auth = Command::new("/usr/bin/osascript")
            .arg("-e")
            .arg(script)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut control = loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    ensure!(ipc::peer_uid(&stream)? == 0, "TUN helper 身份校验失败");
                    break stream;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            };
            if let Some(status) = auth.try_wait()? {
                ensure!(status.success(), "已取消系统授权；SOCKS5 连接保持可用");
            }
            if Instant::now() >= deadline {
                let _ = auth.kill();
                let _ = auth.wait();
                anyhow::bail!("系统授权超时");
            }
            std::thread::sleep(Duration::from_millis(30));
        };
        control.set_read_timeout(Some(Duration::from_secs(8)))?;
        control.set_write_timeout(Some(Duration::from_secs(5)))?;
        ipc::write(&mut control, &plan)?;
        let info: Value = ipc::read(&mut control)?;
        let interface = info["interface"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("helper 未返回接口"))?
            .to_owned();
        let fd = ipc::receive_fd(&control)?;
        let raw = fd.as_raw_fd();
        let mut command = Command::new(forwarder);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        unsafe {
            command.pre_exec(move || {
                if raw != 3 && libc::dup2(raw, 3) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::fcntl(3, libc::F_SETFD, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = command.spawn()?;
        drop(fd);
        let mut input = child.stdin.take().unwrap();
        let init = json!({"interface":interface,"port":port,"dns":plan.dns.first().map(ToString::to_string).unwrap_or_else(||"192.0.2.53".into())});
        writeln!(input, "{init}")?;
        // A bounded reader avoids hanging authorization on a broken forwarder.
        let output = child.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(output);
            let mut line = String::new();
            let result = reader.read_line(&mut line).map(|_| line);
            let _ = tx.send(result);
        });
        let ready = rx.recv_timeout(Duration::from_secs(6));
        if !matches!(ready,Ok(Ok(ref line))if serde_json::from_str::<Value>(line).is_ok_and(|v|v["ready"]==true))
        {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("TUN 转发器启动失败");
        }
        ipc::write(&mut control, &json!({"op":"activate"}))?;
        let activated: Value = ipc::read(&mut control)?;
        if activated["ok"] != true {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("TUN 路由配置失败，已请求回滚");
        }
        Ok(Self {
            control,
            child,
            _input: input,
            _directory: directory,
            interface,
            plan,
        })
    }
    pub fn ping(&mut self) -> Result<()> {
        ensure!(self.child.try_wait()?.is_none(), "TUN 转发器已停止");
        ipc::write(&mut self.control, &json!({"op":"ping"}))
    }
    pub fn update(&mut self, mut plan: Plan) -> Result<()> {
        plan.lease = self.plan.lease.clone();
        plan.validate()?;
        ipc::write(&mut self.control, &json!({"op":"update","plan":plan}))?;
        let response: Value = ipc::read(&mut self.control)?;
        ensure!(response["ok"] == true, "TUN 切换失败，原路由已保留");
        self.plan = plan;
        Ok(())
    }
    pub fn stop(&mut self) {
        let _ = ipc::write(&mut self.control, &json!({"op":"stop"}));
        let _ = self.control.shutdown(std::net::Shutdown::Both);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Drop for Tun {
    fn drop(&mut self) {
        self.stop();
    }
}
