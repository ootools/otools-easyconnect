use anyhow::{Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::net::UnixStream,
    },
};
pub fn read<T: DeserializeOwned>(s: &mut UnixStream) -> Result<T> {
    let mut line = vec![];
    let mut b = [0];
    loop {
        ensure!(line.len() < 65536, "IPC frame too large");
        s.read_exact(&mut b)?;
        if b[0] == b'\n' {
            break;
        }
        line.push(b[0]);
    }
    Ok(serde_json::from_slice(&line)?)
}
pub fn write<T: Serialize>(s: &mut UnixStream, v: &T) -> Result<()> {
    let mut data = serde_json::to_vec(v)?;
    data.push(b'\n');
    s.write_all(&data)?;
    Ok(())
}
#[cfg(target_os = "macos")]
pub fn peer_uid(s: &UnixStream) -> Result<u32> {
    let (mut uid, mut gid) = (0, 0);
    ensure!(
        unsafe { libc::getpeereid(s.as_raw_fd(), &mut uid, &mut gid) } == 0,
        "cannot identify IPC peer"
    );
    Ok(uid)
}
#[cfg(not(target_os = "macos"))]
pub fn peer_uid(_: &UnixStream) -> Result<u32> {
    anyhow::bail!("macOS required")
}
pub fn send_fd(s: &UnixStream, fd: RawFd) -> Result<()> {
    unsafe {
        let mut data = [1u8];
        let mut iov = libc::iovec {
            iov_base: data.as_mut_ptr().cast(),
            iov_len: 1,
        };
        let mut control = [0usize; 16];
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = control.as_mut_ptr().cast();
        msg.msg_controllen = libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as _) as _;
        let cmsg = libc::CMSG_FIRSTHDR(&msg);
        (*cmsg).cmsg_level = libc::SOL_SOCKET;
        (*cmsg).cmsg_type = libc::SCM_RIGHTS;
        (*cmsg).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<RawFd>() as _) as _;
        std::ptr::write_unaligned(libc::CMSG_DATA(cmsg).cast::<RawFd>(), fd);
        ensure!(
            libc::sendmsg(s.as_raw_fd(), &msg, 0) == 1,
            "fd transfer failed"
        );
    }
    Ok(())
}
pub fn receive_fd(s: &UnixStream) -> Result<OwnedFd> {
    unsafe {
        let mut data = [0u8];
        let mut iov = libc::iovec {
            iov_base: data.as_mut_ptr().cast(),
            iov_len: 1,
        };
        let mut control = [0usize; 16];
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = control.as_mut_ptr().cast();
        msg.msg_controllen = std::mem::size_of_val(&control) as _;
        ensure!(
            libc::recvmsg(s.as_raw_fd(), &mut msg, 0) == 1 && msg.msg_flags & libc::MSG_CTRUNC == 0,
            "fd receipt failed"
        );
        let cmsg = libc::CMSG_FIRSTHDR(&msg);
        ensure!(
            !cmsg.is_null()
                && (*cmsg).cmsg_level == libc::SOL_SOCKET
                && (*cmsg).cmsg_type == libc::SCM_RIGHTS
                && (*cmsg).cmsg_len as usize
                    == libc::CMSG_LEN(std::mem::size_of::<RawFd>() as _) as usize,
            "invalid fd message"
        );
        let fd = std::ptr::read_unaligned(libc::CMSG_DATA(cmsg).cast::<RawFd>());
        let owned = OwnedFd::from_raw_fd(fd);
        ensure!(
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) >= 0,
            "cannot protect received fd"
        );
        Ok(owned)
    }
}
