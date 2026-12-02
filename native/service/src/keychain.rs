use anyhow::Result;
use zeroize::Zeroizing;
const SERVICE: &str = "net.lingyun.otools.easyconnect";
#[cfg(target_os = "macos")]
pub fn save(id: &str, password: &str) -> Result<()> {
    security_framework::passwords::set_generic_password(SERVICE, id, password.as_bytes())?;
    Ok(())
}
#[cfg(target_os = "macos")]
pub fn load(id: &str) -> Result<Zeroizing<String>> {
    let bytes = Zeroizing::new(security_framework::passwords::get_generic_password(
        SERVICE, id,
    )?);
    Ok(Zeroizing::new(String::from_utf8(bytes.to_vec())?))
}
#[cfg(target_os = "macos")]
pub fn delete(id: &str) -> Result<()> {
    match security_framework::passwords::delete_generic_password(SERVICE, id) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == -25300 => Ok(()),
        Err(e) => Err(e.into()),
    }
}
#[cfg(not(target_os = "macos"))]
pub fn save(_: &str, _: &str) -> Result<()> {
    anyhow::bail!("当前平台未支持密钥库")
}
#[cfg(not(target_os = "macos"))]
pub fn load(_: &str) -> Result<Zeroizing<String>> {
    anyhow::bail!("当前平台未支持密钥库")
}
#[cfg(not(target_os = "macos"))]
pub fn delete(_: &str) -> Result<()> {
    Ok(())
}
