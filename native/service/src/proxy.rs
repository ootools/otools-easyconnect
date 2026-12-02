use anyhow::{Result, ensure};
use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::RwLock,
    task::JoinSet,
};
#[derive(Default)]
pub struct Selection {
    endpoint: RwLock<Option<SocketAddr>>,
    pub uploaded: AtomicU64,
    pub downloaded: AtomicU64,
}
impl Selection {
    pub async fn set(&self, endpoint: Option<SocketAddr>) {
        assert!(endpoint.is_none_or(|a| a.ip().is_loopback()));
        *self.endpoint.write().await = endpoint;
    }
    pub async fn try_set(&self, a: SocketAddr) -> Result<()> {
        ensure!(a.ip().is_loopback() && a.port() > 0, "代理仅允许回环地址");
        self.set(Some(a)).await;
        Ok(())
    }
}
pub async fn serve(listener: TcpListener, selection: Arc<Selection>) -> Result<()> {
    let mut tasks = JoinSet::new();
    loop {
        tokio::select! {
         result=listener.accept()=>{let(client,peer)=result?;if !peer.ip().is_loopback()||tasks.len()>=256{continue;}let s=selection.clone();tasks.spawn(async move {let _=handle(client,s).await;});},
         _=tasks.join_next(),if !tasks.is_empty()=>{}
        }
    }
}
async fn reply(s: &mut TcpStream, code: u8) -> Result<()> {
    s.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
    Ok(())
}
async fn handle(mut c: TcpStream, selection: Arc<Selection>) -> Result<()> {
    let request = tokio::time::timeout(Duration::from_secs(10), async {
        let mut h = [0; 2];
        c.read_exact(&mut h).await?;
        ensure!(h[0] == 5 && h[1] > 0, "invalid SOCKS greeting");
        let mut methods = vec![0; h[1] as usize];
        c.read_exact(&mut methods).await?;
        if !methods.contains(&0) {
            c.write_all(&[5, 255]).await?;
            anyhow::bail!("authentication unsupported");
        }
        c.write_all(&[5, 0]).await?;
        let mut h = [0; 4];
        c.read_exact(&mut h).await?;
        ensure!(h[0] == 5 && h[2] == 0, "invalid SOCKS request");
        if h[1] != 1 {
            reply(&mut c, 7).await?;
            anyhow::bail!("TCP CONNECT only");
        }
        let mut req = h.to_vec();
        let n = match h[3] {
            1 => 4,
            3 => {
                let n = c.read_u8().await?;
                ensure!(n > 0, "empty domain");
                req.push(n);
                n as usize
            }
            _ => {
                reply(&mut c, 8).await?;
                anyhow::bail!("IPv4/domain only");
            }
        };
        let mut target = vec![0; n + 2];
        c.read_exact(&mut target).await?;
        req.extend(target);
        Ok::<_, anyhow::Error>(req)
    })
    .await??;
    let Some(endpoint) = *selection.endpoint.read().await else {
        return reply(&mut c, 3).await;
    };
    let mut upstream =
        match tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(endpoint)).await {
            Ok(Ok(s)) => s,
            _ => return reply(&mut c, 3).await,
        };
    upstream.write_all(&[5, 1, 0]).await?;
    let mut greeting = [0; 2];
    tokio::time::timeout(Duration::from_secs(10), upstream.read_exact(&mut greeting)).await??;
    ensure!(greeting == [5, 0], "upstream authentication failed");
    upstream.write_all(&request).await?;
    // The response is relayed verbatim; no target DNS lookup or direct fallback occurs here.
    let (cr, cw) = c.split();
    let (ur, uw) = upstream.split();
    tokio::try_join!(
        pump(cr, uw, &selection.uploaded),
        pump(ur, cw, &selection.downloaded)
    )?;
    Ok(())
}
async fn pump<R: tokio::io::AsyncRead + Unpin, W: tokio::io::AsyncWrite + Unpin>(
    mut r: R,
    mut w: W,
    count: &AtomicU64,
) -> Result<()> {
    let mut buf = [0; 16384];
    loop {
        let n = r.read(&mut buf).await?;
        if n == 0 {
            w.shutdown().await?;
            return Ok(());
        }
        w.write_all(&buf[..n]).await?;
        count.fetch_add(n as u64, Ordering::Relaxed);
    }
}
