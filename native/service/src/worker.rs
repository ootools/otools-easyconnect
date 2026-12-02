use crate::{
    auth::{AuthGate, engine_config},
    model::{Profile, Session, now},
    proxy::{Selection, serve},
    resources,
};
use anyhow::Result;
use ec_compat::engine::{
    dns::VpnDnsResolver,
    netstack::VirtualNetstack,
    policy::RoutePolicy,
    proxy::{NameResolver, RejectDomainResolver},
    sms::{self, LoginState},
    socks::SocksServer,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{BufRead, Read, Write},
    sync::{Arc, atomic::Ordering},
    time::Duration,
};
use zeroize::{Zeroize, Zeroizing};
#[derive(Deserialize)]
struct Start {
    profile: Profile,
    attempt_id: String,
    password: String,
}
pub fn emit(v: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = serde_json::to_writer(&mut out, v);
    let _ = out.write_all(b"\n");
    let _ = out.flush();
}
fn event(session: &Session) {
    emit(&json!({"event":"session","session":session}));
}
pub fn run() -> Result<()> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Zeroizing<String>>();
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        loop {
            let mut line = Zeroizing::new(String::new());
            match input.by_ref().take(65537).read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) if line.len() > 65536 => break,
                _ => {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let first = rx
        .blocking_recv()
        .ok_or_else(|| anyhow::anyhow!("缺少连接初始化"))?;
    let mut start: Start = serde_json::from_str(&first)?;
    let password = Zeroizing::new(std::mem::take(&mut start.password));
    let profile = start.profile;
    profile.validate()?;
    let config = engine_config(&profile);
    let mut state = Session::idle(&profile.id);
    state.attempt_id = start.attempt_id.clone();
    state.status = "authenticating".into();
    event(&state);
    let result = (|| -> Result<_> {
        let login = sms::begin(&config, &profile.username, &password);
        drop(password);
        let session = match login? {
            LoginState::Authenticated(s) => s,
            LoginState::Sms(mut pending) => {
                let mut gate = AuthGate::new(&profile.id, &start.attempt_id);
                let info = pending.information()?;
                state.challenge = Some(gate.challenge(&info, now()));
                state.status = "needs-input".into();
                event(&state);
                loop {
                    let Some(line) = rx.blocking_recv() else {
                        gate.cancel();
                        return Ok(None);
                    };
                    let mut cmd: Value = serde_json::from_str(&line)?;
                    if cmd["method"] == "disconnect" {
                        gate.cancel();
                        return Ok(None);
                    }
                    let p = &cmd["params"];
                    let checked = gate.check(
                        p["profileId"].as_str().unwrap_or(""),
                        p["attemptId"].as_str().unwrap_or(""),
                        p["challengeId"].as_str().unwrap_or(""),
                    );
                    if checked.is_err() {
                        continue;
                    }
                    let action = match cmd["method"].as_str() {
                        Some("sms.resend") => gate
                            .reserve_resend(now())
                            .and_then(|_| pending.resend().map_err(Into::into))
                            .map(|info| {
                                state.challenge = Some(gate.challenge(&info, now()));
                            }),
                        Some("sms.submit") => {
                            let mut code = AuthGate::code(p["code"].as_str().unwrap_or(""))?;
                            let result = pending.submit(&code);
                            code.zeroize();
                            if let Some(v) = cmd["params"]["code"].as_str() {
                                let mut erase = v.to_owned();
                                erase.zeroize();
                            }
                            cmd["params"]["code"] = Value::Null;
                            match result {
                                Ok(s) => break s,
                                Err(e) => Err(e.into()),
                            }
                        }
                        _ => Err(anyhow::anyhow!("不支持的认证操作")),
                    };
                    state.error = action.err().map(|e| e.to_string());
                    event(&state);
                }
            }
        };
        state.challenge = None;
        state.error = None;
        state.status = "connecting".into();
        event(&state);
        let xml = session.resource_xml()?;
        let (routes, domains) = resources::merge(&profile, &xml);
        let mut data_config = config.clone();
        data_config["proxy"]["route_ipv4_cidrs"] = json!(routes);
        data_config["proxy"]["route_domains"] = json!(domains);
        let policy = Arc::new(RoutePolicy::from_config(&data_config)?);
        let mut dns = session.dns_servers();
        if dns.is_empty() {
            dns = profile
                .dns_servers
                .iter()
                .filter_map(|s| s.parse().ok())
                .collect();
        }
        let runtime = tokio::runtime::Runtime::new()?;
        let mut retries = 0u32;
        let outcome = loop {
            let plane = match session.establish_data_plane() {
                Ok(plane) => plane,
                Err(e) => break Err(anyhow::Error::from(e)),
            };
            let online=runtime.block_on(async{
   let stack=Arc::new(VirtualNetstack::start(plane,1400)?);let resolver:Arc<dyn NameResolver>=if dns.is_empty(){Arc::new(RejectDomainResolver)}else{Arc::new(VpnDnsResolver::new(stack.clone(),dns.clone(),Duration::from_secs(5))?)};
   let socks=SocksServer::new("127.0.0.1:0".parse()?,stack.clone(),resolver,policy.clone())?.bind().await?;let internal=socks.local_addr()?;
   let listener=tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,profile.socks_port.unwrap_or(0))).await?;let address=listener.local_addr()?;
   let selection=Arc::new(Selection::default());selection.try_set(internal).await?;
   let mut backend=tokio::spawn(async move{socks.serve().await});let mut frontend=tokio::spawn(serve(listener,selection.clone()));
   state.status="connected".into();state.socks_address=Some(address.to_string());state.assigned_ip=Some(stack.assigned_address().to_string());state.connected_at=Some(now());state.resources=routes.clone();state.domains=domains.clone();state.dns_servers=dns.iter().map(ToString::to_string).collect();event(&state);
   let mut tick=tokio::time::interval(Duration::from_secs(2));
   let outcome=loop{tokio::select!{
    cmd=rx.recv()=>{match cmd{Some(cmd)=>{let value:Value=serde_json::from_str(&cmd)?;if value["method"]=="disconnect"{break Ok(());}},None=>break Ok(())}},
    _=tick.tick()=>{if !stack.is_healthy(){break Err(anyhow::anyhow!("VPN 数据通道已断开，请重新连接"));}state.uploaded=selection.uploaded.load(Ordering::Relaxed);state.downloaded=selection.downloaded.load(Ordering::Relaxed);event(&state);},
    _=&mut backend=>break Err(anyhow::anyhow!("VPN SOCKS5 服务已停止")),
    _=&mut frontend=>break Err(anyhow::anyhow!("连接 SOCKS5 入口已停止"))
   }};backend.abort();frontend.abort();outcome
  });
            if online.is_ok()
                || !profile.auto_reconnect
                || retries >= 3
                || state.connected_at.is_none()
            {
                break online;
            }
            retries += 1;
            state.status = "reconnecting".into();
            state.socks_address = None;
            state.error = Some("数据通道中断，正在复用当前会话恢复".into());
            event(&state);
            let cancelled=runtime.block_on(async{tokio::select!{_=tokio::time::sleep(Duration::from_secs(1<<retries))=>false,_=rx.recv()=>true}});
            if cancelled {
                break Ok(());
            }
        };
        drop(runtime);
        let logout = session.logout();
        outcome?;
        logout?;
        Ok(Some(()))
    })();
    state.challenge = None;
    state.socks_address = None;
    state.status = if result.is_ok() {
        "disconnected"
    } else {
        "error"
    }
    .into();
    state.error = result.err().map(|e| e.to_string());
    event(&state);
    Ok(())
}
