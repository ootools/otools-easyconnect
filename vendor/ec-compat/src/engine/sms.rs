//! OTools interactive password + SMS continuation. No secrets leave this module.
use crate::auth::{AuthState, auth_summary};
use crate::engine::session::{AuthenticatedEngineSession, authenticate_http_with_key};
use crate::probe::GatewaySession;
use crate::xml::{first_descendant_text, parse_xml};
use crate::{Error, Result};
use reqwest::Method;
use serde_json::Value;
use std::collections::BTreeMap;
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone)]
pub struct SmsInformation {
    pub masked_phone: Option<String>,
    pub resend_after_seconds: u64,
    pub expires_in_seconds: Option<u64>,
    pub sent: bool,
}
impl SmsInformation {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let xml = parse_xml(bytes, "SMS configuration")?;
        let root = xml.root_element();
        let text = |key| first_descendant_text(root, key);
        let raw = [text("T_SMSINFOR"), text("USER_PHONE")]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
        let masked_phone = if raw.contains('*') {
            Some(
                raw.chars()
                    .filter(|c| c.is_ascii_digit() || *c == '*' || *c == '+')
                    .take(32)
                    .collect(),
            )
        } else if digits.len() >= 7 {
            Some(format!(
                "{}****{}",
                &digits[..3],
                &digits[digits.len() - 4..]
            ))
        } else {
            None
        };
        let message = text("Message");
        let sent = text("SmsSent") == "1"
            || message.contains("验证码已发送")
            || message.to_ascii_lowercase().contains("code sent");
        let resend_after_seconds = text("SmsSendInterval")
            .parse::<u64>()
            .unwrap_or(30)
            .clamp(1, 3600);
        let expires_in_seconds = text("SmsValidTime")
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0 && *n <= 86400);
        Ok(Self {
            masked_phone,
            resend_after_seconds,
            expires_in_seconds,
            sent,
        })
    }
}
pub enum LoginState {
    Authenticated(AuthenticatedEngineSession),
    Sms(PendingAuthentication),
}
pub struct PendingAuthentication {
    http: Option<GatewaySession>,
    config: Value,
    modulus: Option<Zeroizing<String>>,
    exponent: u64,
}
pub fn begin(config: &Value, username: &str, password: &str) -> Result<LoginState> {
    let (http, login, modulus, exponent) = authenticate_http_with_key(config, username, password)?;
    let summary = auth_summary(&login, "password login")?;
    match summary.state {
        AuthState::Authenticated => Ok(LoginState::Authenticated(
            AuthenticatedEngineSession::from_authenticated_http(
                config, http, login, modulus, exponent,
            )?,
        )),
        AuthState::SmsRequired => Ok(LoginState::Sms(PendingAuthentication {
            http: Some(http),
            config: config.clone(),
            modulus: Some(modulus),
            exponent,
        })),
        _ => Err(Error(format!(
            "gateway authentication requires unsupported challenge: {:?}",
            summary.state
        ))),
    }
}
impl PendingAuthentication {
    pub fn information(&self) -> Result<SmsInformation> {
        let (bytes, _, _) = self.http()?.request(
            "sms_information",
            "/por/login_sms.csp?apiversion=1",
            Method::POST,
            None,
        )?;
        SmsInformation::parse(&bytes)
    }
    pub fn resend(&self) -> Result<SmsInformation> {
        let form = BTreeMap::from([
            ("phone_number".into(), String::new()),
            ("phone_index".into(), "0".into()),
        ]);
        let (bytes, _, _) = self.http()?.request(
            "sms_send",
            "/por/post_sms.csp?apiversion=1",
            Method::POST,
            Some(&form),
        )?;
        let doc = parse_xml(&bytes, "SMS sending")?;
        let root = doc.root_element();
        let result = first_descendant_text(root, "Result");
        let error = first_descendant_text(root, "ErrorCode");
        let mut info = SmsInformation::parse(&bytes)?;
        if !info.sent
            && !matches!(result.as_str(), "1" | "2")
            && !matches!(error.as_str(), "1" | "2")
        {
            return Err(Error("网关未确认短信已发送，可能仍在发送间隔内".into()));
        }
        info.sent = true;
        Ok(info)
    }
    pub fn submit(&mut self, code: &str) -> Result<AuthenticatedEngineSession> {
        let code = code.trim();
        if code.is_empty() || code.len() > 64 || code.chars().any(char::is_control) {
            return Err(Error("验证码格式无效".into()));
        }
        let mut form = BTreeMap::from([("svpn_inputsms".into(), code.to_owned())]);
        let result = self.http()?.request(
            "sms_verify",
            "/por/login_sms1.csp?apiversion=1",
            Method::POST,
            Some(&form),
        );
        form.values_mut().for_each(Zeroize::zeroize);
        let (bytes, _, _) = result?;
        let bytes = Zeroizing::new(bytes);
        let summary = auth_summary(&bytes, "SMS verification")?;
        if summary.state != AuthState::Authenticated {
            return Err(Error("验证码未通过或已过期，请重试或重新发送".into()));
        }
        let http = self.http.take().ok_or_else(|| Error("认证已结束".into()))?;
        let modulus = self
            .modulus
            .take()
            .ok_or_else(|| Error("认证密钥已失效".into()))?;
        AuthenticatedEngineSession::from_authenticated_http(
            &self.config,
            http,
            bytes,
            modulus,
            self.exponent,
        )
    }
    fn http(&self) -> Result<&GatewaySession> {
        self.http
            .as_ref()
            .ok_or_else(|| Error("认证已取消或已完成".into()))
    }
}
impl Drop for PendingAuthentication {
    fn drop(&mut self) {
        if let Some(http) = self.http.take() {
            let _ = http.request(
                "logout_pending",
                "/por/logout.csp?apiversion=1",
                Method::GET,
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SmsInformation;
    #[test]
    fn does_not_claim_sent_from_phone_only() {
        let i=SmsInformation::parse(b"<Auth><USER_PHONE>13812345678</USER_PHONE><SmsSendInterval>45</SmsSendInterval></Auth>").unwrap();
        assert!(!i.sent);
        assert_eq!(i.resend_after_seconds, 45);
        assert_eq!(i.masked_phone.as_deref(), Some("138****5678"));
    }
    #[test]
    fn recognizes_explicit_send_and_optional_expiry() {
        let i=SmsInformation::parse("<Auth><Message>验证码已发送到您的手机</Message><SmsSendInterval>30</SmsSendInterval><SmsValidTime>120</SmsValidTime></Auth>".as_bytes()).unwrap();
        assert!(i.sent);
        assert_eq!(i.expires_in_seconds, Some(120));
    }
    #[test]
    fn malformed_sms_response_is_rejected() {
        assert!(SmsInformation::parse(b"not xml").is_err());
    }
}
