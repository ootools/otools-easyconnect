#[cfg(target_os = "macos")]
mod platform {
    include!("tun_macos.rs");
}
#[cfg(target_os = "macos")]
pub use platform::Tun;

#[cfg(not(target_os = "macos"))]
pub struct Tun {
    pub interface: String,
    pub plan: otools_vpn_helper::plan::Plan,
}
#[cfg(not(target_os = "macos"))]
impl Tun {
    pub fn enable(_: otools_vpn_helper::plan::Plan, _: u16) -> anyhow::Result<Self> {
        anyhow::bail!("当前平台暂不支持 TUN；SOCKS5 模式仍可使用")
    }
    pub fn ping(&mut self) -> anyhow::Result<()> {
        Ok(())
    }
    pub fn update(&mut self, plan: otools_vpn_helper::plan::Plan) -> anyhow::Result<()> {
        self.plan = plan;
        anyhow::bail!("当前平台暂不支持 TUN")
    }
    pub fn stop(&mut self) {}
}
#[cfg(not(target_os = "macos"))]
impl Drop for Tun {
    fn drop(&mut self) {
        self.stop();
    }
}
