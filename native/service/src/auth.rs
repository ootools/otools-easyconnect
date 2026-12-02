use crate::model::{Challenge, Profile};
use anyhow::{Result, ensure};
use ec_compat::engine::sms::SmsInformation;
use serde_json::{Value, json};

pub struct AuthGate {
    pub profile_id: String,
    pub attempt_id: String,
    pub challenge_id: String,
    resend_at: u64,
    cancelled: bool,
}
impl AuthGate {
    pub fn new(profile: &str, attempt: &str) -> Self {
        Self {
            profile_id: profile.into(),
            attempt_id: attempt.into(),
            challenge_id: uuid::Uuid::new_v4().to_string(),
            resend_at: 0,
            cancelled: false,
        }
    }
    pub fn check(&self, profile: &str, attempt: &str, challenge: &str) -> Result<()> {
        ensure!(
            !self.cancelled
                && self.profile_id == profile
                && self.attempt_id == attempt
                && self.challenge_id == challenge,
            "短信验证已过期，请使用当前连接的验证码窗口"
        );
        Ok(())
    }
    pub fn reserve_resend(&mut self, now: u64) -> Result<()> {
        ensure!(
            !self.cancelled && now >= self.resend_at,
            "请等待短信发送间隔结束"
        );
        self.resend_at = now + 30;
        Ok(())
    }
    pub fn note_resend_interval(&mut self, now: u64, seconds: u64) {
        self.resend_at = now + seconds.clamp(1, 3600);
    }
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }
    pub fn code(value: &str) -> Result<String> {
        let value = value.trim();
        ensure!(
            !value.is_empty() && value.len() <= 64 && !value.chars().any(char::is_control),
            "验证码格式无效"
        );
        Ok(value.into())
    }
    pub fn challenge(&mut self, info: &SmsInformation, now: u64) -> Challenge {
        if info.sent {
            self.note_resend_interval(now, info.resend_after_seconds);
        }
        Challenge {
            profile_id: self.profile_id.clone(),
            attempt_id: self.attempt_id.clone(),
            challenge_id: self.challenge_id.clone(),
            masked_phone: info.masked_phone.clone(),
            resend_at: (self.resend_at > now).then_some(self.resend_at),
            expires_at: info.expires_in_seconds.map(|s| now + s),
            sent: info.sent,
        }
    }
}
pub fn engine_config(profile: &Profile) -> Value {
    let clean_pin = |s: &Option<String>| s.as_ref().map(|s| s.replace(':', ""));
    json!({"base_url":profile.gateway.trim_end_matches('/'),"timeout_seconds":15,"user_agent":"EasyConnect_mac",
    "tls":{"leaf_sha256":clean_pin(&profile.https_fingerprint)},"modern_tunnel":{"special_tls_leaf_sha256":clean_pin(&profile.tunnel_fingerprint)},
    "endpoints":{"discovery":"/por/login_auth.csp?apiversion=1","password_config":"/public/psw_config?apiversion=1","password_login":"/por/login_psw.csp?anti_replay=1&encrypt=1&apiversion=1","session_config":"/por/conf.csp?apiversion=1","resource_list":"/por/rclist.csp?apiversion=1","logout":"/por/logout.csp?apiversion=1"},
    "proxy":{"auto_resources":true,"route_domains":profile.domains,"route_ipv4_cidrs":profile.routes,"vpn_dns_servers":profile.dns_servers},"tunnel":{"mtu":1400}})
}
