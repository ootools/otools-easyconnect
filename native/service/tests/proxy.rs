use otools_vpn_service::proxy::{Selection, serve};
use std::{net::SocketAddr, sync::Arc};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
async fn peer(tag: u8) -> SocketAddr {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let a = l.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            tokio::spawn(async move {
                let mut h = [0; 3];
                s.read_exact(&mut h).await.unwrap();
                s.write_all(&[5, 0]).await.unwrap();
                let mut req = [0; 10];
                s.read_exact(&mut req).await.unwrap();
                s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
                let mut b = [0; 1];
                while s.read_exact(&mut b).await.is_ok() {
                    s.write_all(&[tag, b[0]]).await.unwrap();
                }
            });
        }
    });
    a
}
async fn connect(a: SocketAddr) -> (TcpStream, u8) {
    let mut s = TcpStream::connect(a).await.unwrap();
    s.write_all(&[5, 1, 0]).await.unwrap();
    let mut h = [0; 2];
    s.read_exact(&mut h).await.unwrap();
    assert_eq!(h, [5, 0]);
    s.write_all(&[5, 1, 0, 1, 10, 1, 2, 3, 0, 80])
        .await
        .unwrap();
    let mut r = [0; 10];
    s.read_exact(&mut r).await.unwrap();
    (s, r[1])
}
#[tokio::test]
async fn switch_pins_old_flows_and_never_falls_back() {
    let selection = Arc::new(Selection::default());
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let a = l.local_addr().unwrap();
    tokio::spawn(serve(l, selection.clone()));
    assert_ne!(connect(a).await.1, 0);
    selection.set(Some(peer(b'A').await)).await;
    let (mut old, r) = connect(a).await;
    assert_eq!(r, 0);
    selection.set(Some(peer(b'B').await)).await;
    let (mut new, r) = connect(a).await;
    assert_eq!(r, 0);
    old.write_all(&[7]).await.unwrap();
    new.write_all(&[8]).await.unwrap();
    let mut b = [0; 2];
    old.read_exact(&mut b).await.unwrap();
    assert_eq!(b, [b'A', 7]);
    new.read_exact(&mut b).await.unwrap();
    assert_eq!(b, [b'B', 8]);
    selection.set(None).await;
    assert_ne!(connect(a).await.1, 0);
    old.write_all(&[9]).await.unwrap();
    old.read_exact(&mut b).await.unwrap();
    assert_eq!(b, [b'A', 9]);
}
#[tokio::test]
async fn refuses_non_loopback_target_selection() {
    let s = Selection::default();
    assert!(s.try_set("8.8.8.8:1080".parse().unwrap()).await.is_err());
}
