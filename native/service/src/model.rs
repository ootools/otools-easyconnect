use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
use url::Url;

fn yes() -> bool {
    true
}
fn proxy_port() -> u16 {
    17890
}
fn default_theme() -> String {
    "system".into()
}
fn default_language() -> String {
    "zh-CN".into()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub gateway: String,
    pub username: String,
    #[serde(default)]
    pub socks_port: Option<u16>,
    #[serde(default = "yes")]
    pub auto_reconnect: bool,
    #[serde(default)]
    pub save_password: bool,
    #[serde(default)]
    pub routes: Vec<String>,
    #[serde(default)]
    pub domains: Vec<String>,
    #[serde(default)]
    pub dns_servers: Vec<String>,
    #[serde(default)]
    pub https_fingerprint: Option<String>,
    #[serde(default)]
    pub tunnel_fingerprint: Option<String>,
}
impl Profile {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.id.is_empty()
                && self.id.len() <= 64
                && self
                    .id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c)),
            "连接 ID 无效"
        );
        ensure!(
            !self.name.trim().is_empty() && self.name.chars().count() <= 80,
            "请输入连接名称（最多 80 字）"
        );
        ensure!(
            !self.username.trim().is_empty()
                && self.username.len() <= 256
                && !self.username.chars().any(char::is_control),
            "用户名无效"
        );
        let url = Url::parse(&self.gateway)?;
        ensure!(
            url.scheme() == "https" && url.host_str().is_some(),
            "网关必须是 HTTPS 地址"
        );
        ensure!(
            url.username().is_empty()
                && url.password().is_none()
                && matches!(url.path(), "" | "/")
                && url.query().is_none()
                && url.fragment().is_none(),
            "网关地址不能包含凭据、路径或参数"
        );
        if let Some(port) = self.socks_port {
            validate_port(port)?;
        }
        ensure!(
            self.routes.len() <= 2048 && self.domains.len() <= 2048 && self.dns_servers.len() <= 8,
            "配置条目过多"
        );
        for route in &self.routes {
            validate_cidr(route)?;
        }
        for domain in &self.domains {
            ensure!(valid_domain(domain), "域名规则无效");
        }
        for dns in &self.dns_servers {
            let ip: Ipv4Addr = dns.parse()?;
            ensure!(
                !ip.is_unspecified() && !ip.is_multicast() && !ip.is_loopback(),
                "DNS 地址无效"
            );
        }
        for pin in [&self.https_fingerprint, &self.tunnel_fingerprint]
            .into_iter()
            .flatten()
        {
            let pin = pin.replace(':', "");
            ensure!(
                pin.len() == 64 && pin.bytes().all(|c| c.is_ascii_hexdigit()),
                "证书指纹须为 SHA-256（64 位十六进制）"
            );
        }
        Ok(())
    }
}
pub fn validate_port(port: u16) -> Result<()> {
    ensure!(port >= 1024, "代理端口须在 1024–65535 之间");
    Ok(())
}
pub fn validate_cidr(value: &str) -> Result<(Ipv4Addr, u8)> {
    let (host, prefix) = value
        .split_once('/')
        .ok_or_else(|| anyhow::anyhow!("网段须使用 IPv4 CIDR"))?;
    let ip: Ipv4Addr = host.parse()?;
    let prefix: u8 = prefix.parse()?;
    ensure!(
        (1..=32).contains(&prefix)
            && !ip.is_loopback()
            && !ip.is_multicast()
            && !ip.is_unspecified(),
        "资源网段无效"
    );
    Ok((ip, prefix))
}
pub fn valid_domain(value: &str) -> bool {
    let value = value.strip_prefix("*.").unwrap_or(value);
    !value.is_empty()
        && value.len() <= 253
        && value.split('.').all(|p| {
            !p.is_empty()
                && p.len() <= 63
                && !p.starts_with('-')
                && !p.ends_with('-')
                && p.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    #[serde(default = "proxy_port")]
    pub proxy_port: u16,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_language")]
    pub language: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            proxy_port: proxy_port(),
            theme: default_theme(),
            language: default_language(),
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<()> {
        validate_port(self.proxy_port)?;
        if !["system", "light", "dark"].contains(&self.theme.as_str())
            || !["zh-CN", "en"].contains(&self.language.as_str())
        {
            bail!("设置值无效");
        }
        Ok(())
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Challenge {
    pub profile_id: String,
    pub attempt_id: String,
    pub challenge_id: String,
    pub masked_phone: Option<String>,
    pub resend_at: Option<u64>,
    pub expires_at: Option<u64>,
    pub sent: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub profile_id: String,
    pub attempt_id: String,
    pub status: String,
    pub socks_address: Option<String>,
    pub assigned_ip: Option<String>,
    pub connected_at: Option<u64>,
    pub uploaded: u64,
    pub downloaded: u64,
    pub error: Option<String>,
    pub challenge: Option<Challenge>,
    #[serde(default)]
    pub resources: Vec<String>,
    #[serde(default)]
    pub domains: Vec<String>,
    #[serde(default)]
    pub dns_servers: Vec<String>,
}
impl Session {
    pub fn idle(id: &str) -> Self {
        Self {
            profile_id: id.into(),
            attempt_id: String::new(),
            status: "disconnected".into(),
            socks_address: None,
            assigned_ip: None,
            connected_at: None,
            uploaded: 0,
            downloaded: 0,
            error: None,
            challenge: None,
            resources: vec![],
            domains: vec![],
            dns_servers: vec![],
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TunState {
    pub enabled: bool,
    pub state: String,
    pub interface: Option<String>,
    pub error: Option<String>,
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
