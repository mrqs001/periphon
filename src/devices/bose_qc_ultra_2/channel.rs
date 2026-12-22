//! Bose BMAP frames on the QC Ultra 2 RFCOMM service.
use std::{
    collections::BTreeMap,
    io::{self, Read, Write},
    net::TcpStream,
    os::fd::{AsRawFd, FromRawFd},
    time::{Duration, Instant},
};
pub type Key = (u8, u8);
pub struct Channel {
    socket: TcpStream,
    buf: Vec<u8>,
}
#[repr(C)]
struct RcAddress {
    family: libc::sa_family_t,
    addr: [u8; 6],
    channel: u8,
}

// The same QC Ultra 2 can accept BMAP on 2 in one session and only on 1
// in another. Limit fallback to opening the transport. Never replay a command.
fn open_port<T>(mut open: impl FnMut(u8) -> io::Result<T>) -> io::Result<T> {
    match open(2) {
        Err(e) if matches!(e.raw_os_error(), Some(libc::ECONNREFUSED | libc::EBUSY)) => open(1),
        result => result,
    }
}

impl Channel {
    pub fn connect(address: &str) -> io::Result<Self> {
        let bytes: Vec<_> = address
            .split(':')
            .rev()
            .map(|b| u8::from_str_radix(b, 16).map_err(io::Error::other))
            .collect::<io::Result<_>>()?;
        let addr = bytes
            .try_into()
            .map_err(|_| io::Error::other("Invalid Bluetooth address"))?;
        let mut c = open_port(|channel| Self::open(addr, channel))?;
        if !c.get((0, 3))?.starts_with(&[0x40, 0x82]) {
            return Err(io::Error::other("Unrecognized headphone product"));
        }
        Ok(c)
    }

    fn open(addr: [u8; 6], channel: u8) -> io::Result<Self> {
        let addr = RcAddress {
            family: libc::AF_BLUETOOTH as _,
            addr,
            channel,
        };
        // RFCOMM uses a Linux stream fd. TcpStream only supplies ordinary fd I/O and socket timeouts.
        let fd = unsafe {
            libc::socket(
                libc::AF_BLUETOOTH,
                libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
                3,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let socket = unsafe { TcpStream::from_raw_fd(fd) };
        let ret = unsafe {
            libc::connect(
                fd,
                (&addr as *const RcAddress).cast(),
                std::mem::size_of::<RcAddress>() as _,
            )
        };
        if ret < 0 {
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(libc::EINPROGRESS) {
                return Err(e);
            }
            let mut p = libc::pollfd {
                fd,
                events: libc::POLLOUT,
                revents: 0,
            };
            let n = unsafe { libc::poll(&mut p, 1, 3000) };
            if n <= 0 {
                return Err(io::Error::other(
                    "Bluetooth settings channel did not connect",
                ));
            }
            if let Some(e) = socket.take_error()? {
                return Err(e);
            }
        }
        socket.set_nonblocking(false)?;
        socket.set_write_timeout(Some(Duration::from_secs(2)))?;
        Ok(Self {
            socket,
            buf: vec![],
        })
    }
    fn take(&mut self) -> Option<(Key, u8, Vec<u8>)> {
        if self.buf.len() < 4 {
            return None;
        }
        let end = 4 + self.buf[3] as usize;
        if self.buf.len() < end {
            return None;
        }
        let frame: Vec<_> = self.buf.drain(..end).collect();
        Some(((frame[0], frame[1]), frame[2] & 15, frame[4..].to_vec()))
    }
    fn request(
        &mut self,
        key: Key,
        op: u8,
        args: &[u8],
        mut seen: impl FnMut(Key, u8, &[u8]),
    ) -> io::Result<Vec<u8>> {
        let mut chunk = [0; 1024];
        for _ in 0..16 {
            let n = unsafe {
                libc::recv(
                    self.socket.as_raw_fd(),
                    chunk.as_mut_ptr().cast(),
                    chunk.len(),
                    libc::MSG_DONTWAIT,
                )
            };
            if n <= 0 {
                break;
            }
            self.buf.extend(&chunk[..n as usize]);
        }
        while self.take().is_some() {}
        let mut msg = vec![
            key.0,
            key.1,
            op,
            u8::try_from(args.len()).map_err(io::Error::other)?,
        ];
        msg.extend(args);
        self.socket.write_all(&msg)?;
        let deadline = Instant::now() + Duration::from_millis(1700);
        loop {
            if Instant::now() >= deadline {
                return Err(io::Error::other("Headphones did not confirm the request"));
            }
            if let Some((k, o, p)) = self.take() {
                if k == key && o == 4 {
                    return Err(io::Error::new(
                        io::ErrorKind::Unsupported,
                        "Headphones declined the request",
                    ));
                }
                seen(k, o, &p);
                if k == key
                    && o == if op == 5 { 6 } else { 3 }
                    && (key != (31, 6) || op != 2 || p.first() == args.first())
                {
                    return Ok(p);
                }
                continue;
            }
            self.socket.set_read_timeout(Some(
                (deadline - Instant::now()).max(Duration::from_millis(1)),
            ))?;
            let n = self.socket.read(&mut chunk)?;
            if n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Headphones disconnected",
                ));
            }
            self.buf.extend(&chunk[..n]);
        }
    }
    pub fn get(&mut self, k: Key) -> io::Result<Vec<u8>> {
        self.exchange(k, 1, &[])
    }
    pub fn exchange(&mut self, k: Key, op: u8, p: &[u8]) -> io::Result<Vec<u8>> {
        self.request(k, op, p, |_, _, _| {})
    }
    pub fn catalogue(&mut self) -> io::Result<BTreeMap<u8, Vec<u8>>> {
        let mut records = BTreeMap::new();
        self.request((31, 1), 5, &[], |k, o, p| {
            if k == (31, 6) && o == 3 && p.len() == 48 && p[0] <= 10 {
                records.insert(p[0], p.to_vec());
            }
        })?;
        Ok(records)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_connection_uses_only_the_primary_port() {
        let mut attempts = Vec::new();
        let port = open_port(|n| {
            attempts.push(n);
            Ok(n)
        })
        .unwrap();
        assert_eq!(port, 2);
        assert_eq!(attempts, [2]);
    }

    #[test]
    fn refused_or_busy_primary_uses_the_second_port_once() {
        for error in [libc::ECONNREFUSED, libc::EBUSY] {
            let mut attempts = Vec::new();
            let port = open_port(|n| {
                attempts.push(n);
                if n == 2 {
                    Err(io::Error::from_raw_os_error(error))
                } else {
                    Ok(n)
                }
            })
            .unwrap();
            assert_eq!(port, 1);
            assert_eq!(attempts, [2, 1]);
        }
    }

    #[test]
    fn stops_after_both_ports_or_a_non_port_error() {
        for (error, expected) in [
            (libc::ECONNREFUSED, 2),
            (libc::EACCES, 1),
            (libc::ENETDOWN, 1),
        ] {
            let mut attempts = 0;
            let result = open_port::<()>(|_| {
                attempts += 1;
                Err(io::Error::from_raw_os_error(error))
            });
            assert_eq!(result.unwrap_err().raw_os_error(), Some(error));
            assert_eq!(attempts, expected);
        }
    }
}
