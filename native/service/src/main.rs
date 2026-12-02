fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [arg] if arg == "--worker" => otools_vpn_service::worker::run(),
        [arg] if arg == "--version" => {
            println!("otools-vpn-service {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        [] => tokio::runtime::Runtime::new()
            .and_then(|rt| {
                rt.block_on(otools_vpn_service::supervisor::run())
                    .map_err(std::io::Error::other)
            })
            .map_err(Into::into),
        _ => Err(anyhow::anyhow!("不支持的启动参数")),
    };
    if result.is_err() {
        eprintln!("EasyConnect 服务停止：初始化或连接操作失败");
        std::process::exit(1);
    }
}
