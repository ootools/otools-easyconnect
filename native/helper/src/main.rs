use std::io::Read;
fn run() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--dry-run"] {
        let mut bytes = vec![];
        std::io::stdin().take(65537).read_to_end(&mut bytes)?;
        anyhow::ensure!(bytes.len() <= 65536, "plan too large");
        let plan: otools_vpn_helper::plan::Plan = serde_json::from_slice(&bytes)?;
        println!("{}", serde_json::to_string(&plan.effective_routes()?)?);
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if args.len() == 4 && args[0] == "--socket" && args[2] == "--uid" {
        return otools_vpn_helper::macos::run(std::path::Path::new(&args[1]), args[3].parse()?);
    }
    anyhow::bail!("invalid helper arguments")
}
fn main() {
    if run().is_err() {
        eprintln!("TUN helper refused or safely stopped");
        std::process::exit(1);
    }
}
