use crate::{
    model::{Profile, Session, Settings, TunState},
    protocol::{Request, RpcError, response},
    proxy::{Selection, serve},
    store::Store,
    worker::emit,
};
use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};
use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    process::{Child, ChildStdin, Command},
    sync::mpsc,
};
use zeroize::Zeroize;

fn connection_password(params: &Value) -> Result<zeroize::Zeroizing<String>> {
    let password = params["password"]
        .as_str()
        .filter(|password| !password.is_empty())
        .ok_or_else(|| anyhow::anyhow!("请输入本次连接密码"))?;
    ensure!(password.len() <= 16384, "密码过长");
    Ok(zeroize::Zeroizing::new(password.to_owned()))
}

struct Worker {
    child: Child,
    input: ChildStdin,
    attempt: String,
}
struct Supervisor {
    store: Store,
    workers: HashMap<String, Worker>,
    sessions: HashMap<String, Session>,
    selected: Option<String>,
    selection: Arc<Selection>,
    proxy_task: tokio::task::JoinHandle<Result<()>>,
    sender: mpsc::Sender<(String, String, Value)>,
    tun: TunState,
    tunnel: Option<crate::tun::Tun>,
    proxy_port: u16,
}
impl Supervisor {
    fn snapshot(&self) -> Value {
        let mut sessions: Vec<_> = self.sessions.values().collect();
        sessions.sort_by_key(|s| &s.profile_id);
        json!({"profiles":self.store.profiles(),"settings":self.store.settings(),"sessions":sessions,"selectedId":self.selected,"proxyAddress":format!("127.0.0.1:{}",self.proxy_port),"tun":self.tun,"version":env!("CARGO_PKG_VERSION"),"capabilities":{"platform":"macos","tcp":true,"udp":false,"ipv6":false}})
    }
    fn publish(&self) {
        emit(&json!({"event":"snapshot","snapshot":self.snapshot()}));
    }
    async fn refresh_selection(&self) {
        let endpoint = self
            .selected
            .as_ref()
            .and_then(|id| self.sessions.get(id))
            .filter(|s| s.status == "connected")
            .and_then(|s| s.socks_address.as_ref())
            .and_then(|s| s.parse().ok());
        self.selection.set(endpoint).await;
    }
    async fn tun_plan(&self, id: &str) -> Result<otools_vpn_helper::plan::Plan> {
        let session = self
            .sessions
            .get(id)
            .filter(|s| s.status == "connected")
            .ok_or_else(|| anyhow::anyhow!("请先连接 VPN"))?;
        let mut gateways = std::collections::BTreeSet::new();
        for p in self
            .store
            .profiles()
            .iter()
            .filter(|p| self.workers.contains_key(&p.id) || p.id == id)
        {
            let u = url::Url::parse(&p.gateway)?;
            let addresses = tokio::time::timeout(
                Duration::from_secs(5),
                tokio::net::lookup_host((
                    u.host_str().unwrap(),
                    u.port_or_known_default().unwrap(),
                )),
            )
            .await??;
            for a in addresses {
                if let std::net::IpAddr::V4(ip) = a.ip() {
                    gateways.insert(ip);
                }
            }
        }
        let plan = otools_vpn_helper::plan::Plan {
            lease: uuid::Uuid::new_v4().simple().to_string(),
            routes: session.resources.clone(),
            domains: session.domains.clone(),
            dns: session
                .dns_servers
                .iter()
                .map(|s| s.parse())
                .collect::<std::result::Result<_, _>>()?,
            gateways: gateways.into_iter().collect(),
        };
        plan.validate()?;
        Ok(plan)
    }
    fn stop_tun(&mut self) {
        self.tunnel.take();
        self.tun = TunState::default();
    }
    async fn apply_config(&mut self, profiles: Vec<Profile>, settings: Settings) -> Result<()> {
        let mut next_store = Store::empty();
        next_store.replace(profiles, settings)?;
        let next_port = next_store.settings().proxy_port;
        if self
            .store
            .matches(next_store.profiles(), next_store.settings())
            && self.proxy_port == next_port
        {
            return Ok(());
        }
        ensure!(self.workers.is_empty(), "请先断开连接再应用新的统一配置");
        ensure!(!self.tun.enabled, "请先关闭 TUN 再应用新的统一配置");
        let listener = if self.proxy_port == next_port {
            None
        } else {
            Some(TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, next_port)).await?)
        };
        self.sessions.retain(|id, _| {
            next_store
                .profiles()
                .iter()
                .any(|profile| &profile.id == id)
        });
        if self.selected.as_ref().is_some_and(|id| {
            !next_store
                .profiles()
                .iter()
                .any(|profile| &profile.id == id)
        }) {
            self.selected = None;
        }
        self.store = next_store;
        if let Some(listener) = listener {
            self.proxy_task.abort();
            self.proxy_task = tokio::spawn(serve(listener, self.selection.clone()));
            self.proxy_port = next_port;
        }
        Ok(())
    }

    async fn stop(&mut self, id: &str) -> Result<()> {
        if self.tun.enabled && self.selected.as_deref() == Some(id) {
            self.stop_tun();
        }
        if let Some(mut w) = self.workers.remove(id) {
            let _ = w.input.write_all(b"{\"method\":\"disconnect\"}\n").await;
            drop(w.input);
            if tokio::time::timeout(Duration::from_secs(4), w.child.wait())
                .await
                .is_err()
            {
                let _ = w.child.kill().await;
                let _ = w.child.wait().await;
            }
        }
        self.sessions.insert(id.into(), Session::idle(id));
        self.refresh_selection().await;
        Ok(())
    }
    async fn request(&mut self, method: &str, params: &mut Value) -> Result<Value> {
        let id = params["profileId"].as_str().unwrap_or("").to_owned();
        match method {
            "snapshot" => return Ok(self.snapshot()),
            "config.apply" => {
                let profiles: Vec<Profile> = serde_json::from_value(params["profiles"].clone())?;
                let settings: Settings = serde_json::from_value(params["settings"].clone())?;
                self.apply_config(profiles, settings).await?;
            }
            "profiles.save" => {
                let p: Profile = serde_json::from_value(params["profile"].clone())?;
                p.validate()?;
                ensure!(
                    !self.workers.contains_key(&p.id),
                    "请先断开该连接再修改配置"
                );
                ensure!(
                    p.socks_port != Some(self.store.settings().proxy_port),
                    "连接端口不能与统一入口相同"
                );
                self.store.upsert(p)?;
            }
            "profiles.delete" => {
                self.stop(&id).await?;
                self.store.delete(&id)?;
                self.sessions.remove(&id);
                if self.selected.as_deref() == Some(&id) {
                    self.selected = None;
                }
            }
            "connect" => {
                ensure!(!self.workers.contains_key(&id), "连接正在运行");
                let p = self
                    .store
                    .profiles()
                    .iter()
                    .find(|p| p.id == id)
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("连接不存在"))?;
                let mut password = connection_password(params)?;
                if let Some(tunnel) = self.tunnel.as_mut() {
                    let mut plan = tunnel.plan.clone();
                    let u = url::Url::parse(&p.gateway)?;
                    let addresses = tokio::time::timeout(
                        Duration::from_secs(5),
                        tokio::net::lookup_host((
                            u.host_str().unwrap(),
                            u.port_or_known_default().unwrap(),
                        )),
                    )
                    .await??;
                    for a in addresses {
                        if let std::net::IpAddr::V4(ip) = a.ip() {
                            if !plan.gateways.contains(&ip) {
                                plan.gateways.push(ip);
                            }
                        }
                    }
                    tunnel.update(plan)?;
                }
                let attempt = uuid::Uuid::new_v4().to_string();
                let mut cmd = Command::new(std::env::current_exe()?);
                cmd.arg("--worker")
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::null())
                    .kill_on_drop(true);
                let mut child = cmd.spawn()?;
                let mut input = child
                    .stdin
                    .take()
                    .ok_or_else(|| anyhow::anyhow!("无法创建 worker 通道"))?;
                let output = child
                    .stdout
                    .take()
                    .ok_or_else(|| anyhow::anyhow!("无法读取 worker 通道"))?;
                let mut init =
                    json!({"profile":p,"attempt_id":attempt,"password":password.as_str()});
                let mut encoded = serde_json::to_vec(&init)?;
                encoded.push(b'\n');
                input.write_all(&encoded).await?;
                encoded.zeroize();
                password.zeroize();
                init["password"] = Value::Null;
                let sender = self.sender.clone();
                let profile_id = id.clone();
                let generation = attempt.clone();
                tokio::spawn(async move {
                    let mut lines = BufReader::new(output).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if line.len() > 65536 {
                            break;
                        }
                        if let Ok(v) = serde_json::from_str(&line) {
                            if sender
                                .send((profile_id.clone(), generation.clone(), v))
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                });
                let mut state = Session::idle(&id);
                state.attempt_id = attempt.clone();
                state.status = "authenticating".into();
                self.sessions.insert(id.clone(), state);
                self.workers.insert(
                    id.clone(),
                    Worker {
                        child,
                        input,
                        attempt,
                    },
                );
                if self.selected.is_none() {
                    self.selected = Some(id);
                }
            }
            "disconnect" | "sms.cancel" => {
                self.stop(&id).await?;
            }
            "select" => {
                ensure!(
                    self.sessions
                        .get(&id)
                        .is_some_and(|s| s.status == "connected"),
                    "只能切换到已连接的 VPN"
                );
                if self.tun.enabled {
                    let plan = self.tun_plan(&id).await?;
                    self.selection.set(None).await;
                    let update = self
                        .tunnel
                        .as_mut()
                        .ok_or_else(|| anyhow::anyhow!("TUN 未就绪"))?
                        .update(plan);
                    if let Err(error) = update {
                        self.refresh_selection().await;
                        return Err(error);
                    }
                }
                self.selected = Some(id);
                self.refresh_selection().await;
            }
            "sms.submit" | "sms.resend" => {
                let worker = self
                    .workers
                    .get_mut(&id)
                    .ok_or_else(|| anyhow::anyhow!("连接已结束"))?;
                let session = self
                    .sessions
                    .get(&id)
                    .ok_or_else(|| anyhow::anyhow!("连接已结束"))?;
                let challenge = session
                    .challenge
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("当前连接不需要验证码"))?;
                ensure!(
                    params["attemptId"] == challenge.attempt_id
                        && params["challengeId"] == challenge.challenge_id,
                    "验证码窗口已过期"
                );
                let mut line = serde_json::to_vec(&json!({"method":method,"params":params}))?;
                line.push(b'\n');
                worker.input.write_all(&line).await?;
                line.zeroize();
            }
            "settings.save" => {
                let settings: Settings = serde_json::from_value(params["settings"].clone())?;
                settings.validate()?;
                if settings.proxy_port != self.store.settings().proxy_port {
                    ensure!(!self.tun.enabled, "请先关闭 TUN 再修改端口");
                    let next_port = settings.proxy_port;
                    let listener =
                        TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, settings.proxy_port))
                            .await?;
                    self.store.set_settings(settings)?;
                    self.proxy_task.abort();
                    self.proxy_task = tokio::spawn(serve(listener, self.selection.clone()));
                    self.proxy_port = next_port;
                } else {
                    self.store.set_settings(settings)?;
                }
            }
            "certificate.inspect" => {
                let gateway = params["gateway"]
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("缺少网关地址"))?
                    .to_owned();
                let pin = tokio::task::spawn_blocking(move || {
                    ec_compat::trust::fetch_certificate_sha256(&gateway)
                })
                .await??;
                return Ok(json!({"sha256":pin}));
            }
            "tun.enable" => {
                ensure!(self.tunnel.is_none(), "TUN 已开启");
                let id = self
                    .selected
                    .clone()
                    .ok_or_else(|| anyhow::anyhow!("请先选择已连接的 VPN"))?;
                let plan = self.tun_plan(&id).await?;
                let port = self.store.settings().proxy_port;
                let tunnel =
                    tokio::task::spawn_blocking(move || crate::tun::Tun::enable(plan, port))
                        .await??;
                self.tun = TunState {
                    enabled: true,
                    state: "active".into(),
                    interface: Some(tunnel.interface.clone()),
                    error: None,
                };
                self.tunnel = Some(tunnel);
            }
            "tun.disable" => {
                self.stop_tun();
            }
            _ => bail!("未知操作"),
        }
        self.refresh_selection().await;
        self.publish();
        Ok(json!({"accepted":true}))
    }
}
pub async fn run() -> Result<()> {
    let root = std::env::var_os("OTOOLS_VPN_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                .join("Library/Application Support/OTools/EasyConnect")
        });
    std::fs::create_dir_all(&root)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700))?;
    }
    let lock = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("supervisor.lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock)
        .map_err(|_| anyhow::anyhow!("后台服务已运行，请重新打开插件"))?;
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let proxy_port = listener.local_addr()?.port();
    let store = Store::empty();
    let selection = Arc::new(Selection::default());
    let proxy_task = tokio::spawn(serve(listener, selection.clone()));
    let (sender, mut events) = mpsc::channel(128);
    let mut s = Supervisor {
        store,
        workers: HashMap::new(),
        sessions: HashMap::new(),
        selected: None,
        selection,
        proxy_task,
        sender,
        tun: TunState::default(),
        tunnel: None,
        proxy_port,
    };
    let (input_tx, mut input) = mpsc::channel::<zeroize::Zeroizing<String>>(64);
    std::thread::spawn(move || {
        use std::io::{BufRead, Read};
        let mut stdin = std::io::stdin().lock();
        loop {
            let mut line = zeroize::Zeroizing::new(String::new());
            match stdin.by_ref().take(65537).read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) if line.len() > 65536 => break,
                _ => {
                    if input_tx.blocking_send(line).is_err() {
                        break;
                    }
                }
            }
        }
    });
    emit(&json!({"event":"ready","protocol":1}));
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tokio::select! {
         line=input.recv()=>{let Some(line)=line else{break;};let mut request:Request=match serde_json::from_str(&line){Ok(v)=>v,Err(_)=>{emit(&response(Value::Null,Err(RpcError{code:"invalid_request".into(),message:"请求格式无效".into()})));continue;}};
          let shutdown=request.method=="shutdown";let result=if shutdown{Ok(json!({"accepted":true}))}else{s.request(&request.method,&mut request.params).await};
          if let Some(Value::String(secret))=request.params.get_mut("password"){secret.zeroize();}if let Some(Value::String(secret))=request.params.get_mut("code"){secret.zeroize();}
          emit(&response(request.id,result.map_err(|e|RpcError{code:"operation_failed".into(),message:e.to_string()})));if shutdown{break;}
         },
         event=events.recv()=>{if let Some((id,attempt,event))=event{if s.workers.get(&id).is_some_and(|w|w.attempt==attempt){if let Ok(state)=serde_json::from_value::<Session>(event["session"].clone()){if state.profile_id==id&&state.attempt_id==attempt{s.sessions.insert(id,state);s.refresh_selection().await;s.publish();}}}}},
         _=tick.tick()=>{if let Some(tunnel)=s.tunnel.as_mut(){if let Err(e)=tunnel.ping(){let message=e.to_string();s.stop_tun();s.tun.state="error".into();s.tun.error=Some(message);s.publish();}}let mut ended=vec![];for(id,w)in &mut s.workers{if w.child.try_wait()?.is_some(){ended.push(id.clone());}}for id in ended{s.workers.remove(&id);if let Some(state)=s.sessions.get_mut(&id){if !["error","disconnected"].contains(&state.status.as_str()){state.status="error".into();state.error=Some("连接进程已停止，请重新连接".into());}state.socks_address=None;state.challenge=None;}s.refresh_selection().await;s.publish();}},
         _=tokio::signal::ctrl_c()=>break
        }
    }
    s.stop_tun();
    for id in s.workers.keys().cloned().collect::<Vec<_>>() {
        let _ = s.stop(&id).await;
    }
    s.proxy_task.abort();
    drop(lock);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::connection_password;
    use serde_json::json;

    #[test]
    fn connection_never_loads_a_password_from_a_persistence_preference() {
        assert!(
            connection_password(&json!({"profileId": "office", "savePassword": true})).is_err()
        );
        assert!(connection_password(&json!({"profileId": "office", "password": ""})).is_err());
        assert!(connection_password(&json!({"password": 123})).is_err());
    }

    #[test]
    fn connection_accepts_only_a_bounded_explicit_rpc_password() {
        let value =
            connection_password(&json!({"password": " 001234 ", "savePassword": false})).unwrap();
        assert_eq!(value.as_str(), " 001234 ");
        assert!(connection_password(&json!({"password": "a".repeat(16385)})).is_err());
    }
}
