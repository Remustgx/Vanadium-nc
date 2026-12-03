//! Transport to the controller: serial port, and TCP for grblHAL
//! (Ethernet / WiFi boards, telnet port 23).

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

pub trait Transport: Send {
    fn send(&mut self, d: &[u8]) -> io::Result<()>;
    /// Reads what has arrived; 0 if nothing after a short delay (never blocks for long).
    fn recv(&mut self, b: &mut [u8]) -> io::Result<usize>;
}

#[cfg(not(target_arch = "wasm32"))]
pub struct SerialT(pub Box<dyn serialport::SerialPort>);

#[cfg(not(target_arch = "wasm32"))]
impl Transport for SerialT {
    fn send(&mut self, d: &[u8]) -> io::Result<()> {
        self.0.write_all(d)
    }
    fn recv(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self.0.read(b) {
            Err(e) if e.kind() == io::ErrorKind::TimedOut => Ok(0),
            r => r,
        }
    }
}

/// grblHAL over the network (raw "telnet", port 23 by default).
pub struct TcpT(pub TcpStream);

impl TcpT {
    pub fn open(addr: &str) -> io::Result<Self> {
        use std::net::ToSocketAddrs;
        let addr = if addr.contains(':') {
            addr.to_string()
        } else {
            format!("{addr}:23")
        };
        let sa = addr
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "adresse introuvable"))?;
        let s = TcpStream::connect_timeout(&sa, Duration::from_secs(3))?;
        s.set_read_timeout(Some(Duration::from_millis(10)))?;
        s.set_nodelay(true)?;
        Ok(Self(s))
    }
}

impl Transport for TcpT {
    fn send(&mut self, d: &[u8]) -> io::Result<()> {
        self.0.write_all(d)
    }
    fn recv(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self.0.read(b) {
            Ok(0) => Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "connexion fermée",
            )),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                Ok(0)
            }
            r => r,
        }
    }
}
