//! One temporary loopback port. Only the system browser sees the primary login.
use super::{Pending, CANCELLED, TIMEOUT};
use crate::http::{Error, Result};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};
const LOCAL: Error = Error("Can’t open local sign-in. Use your Bluesky password.");
struct Connection {
    stream: TcpStream,
    input: Vec<u8>,
    start: Instant,
}
pub struct Browser {
    socket: TcpListener,
    sockets: Vec<Connection>,
    pub port: u16,
}
impl Browser {
    pub fn bind() -> Result<Self> {
        let socket = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| LOCAL)?;
        socket.set_nonblocking(true).map_err(|_| LOCAL)?;
        let port = socket.local_addr().map_err(|_| LOCAL)?.port();
        Ok(Self {
            socket,
            sockets: vec![],
            port,
        })
    }
    /// Poll from the sign-in worker even while another app has focus.
    pub fn poll(&mut self, p: &Pending) -> Result<Option<String>> {
        if p.remaining() == 0 {
            return Err(TIMEOUT);
        }
        if self.sockets.len() < 4 {
            if let Ok((stream, peer)) = self.socket.accept() {
                if peer.ip().is_loopback() && stream.set_nonblocking(true).is_ok() {
                    self.sockets.push(Connection {
                        stream,
                        input: vec![],
                        start: Instant::now(),
                    })
                }
            }
        }
        let mut result = Ok(None);
        self.sockets.retain_mut(|conn|{
            if conn.start.elapsed()>Duration::from_secs(4)||!matches!(result,Ok(None)){return false}
            let mut buf=[0;2048];
            match conn.stream.read(&mut buf){
                Ok(0)=>return false,
                Ok(n)=>conn.input.extend_from_slice(&buf[..n]),
                Err(e)=>return e.kind()==std::io::ErrorKind::WouldBlock,
            }
            if conn.input.len()>12*1024{return false}
            if !conn.input.windows(4).any(|w|w==b"\r\n\r\n"){return true}
            let (status,location,message)=match parse(&conn.input,self.port){
                Some("/")=>("302 Found",format!("Location: {}\r\n",p.authorize),"Continue to Bluesky."),
                Some(path) if p.callback(path).is_ok()=>{
                    result=Ok(Some(path.into()));
                    ("200 OK",String::new(),"Return to VioletSky to finish signing in.")
                }
                Some(path) if p.callback(path)==Err(CANCELLED)=>{
                    result=Err(CANCELLED);
                    ("200 OK",String::new(),"Sign-in cancelled. Return to VioletSky.")
                }
                _=>("400 Bad Request",String::new(),"Return to VioletSky and try again."),
            };
            let _=write!(conn.stream,"HTTP/1.1 {status}\r\n{location}Content-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n{message}",message.len());
            false
        });
        result
    }
}
fn parse(buf: &[u8], port: u16) -> Option<&str> {
    let mut lines = std::str::from_utf8(buf).ok()?.split("\r\n");
    let mut req = lines.next()?.split(' ');
    if req.next()? != "GET" {
        return None;
    }
    let path = req.next()?;
    if !matches!(req.next()?, "HTTP/1.1" | "HTTP/1.0") || req.next().is_some() {
        return None;
    }
    let mut hosts = lines
        .take_while(|l| !l.is_empty())
        .filter_map(|s| s.split_once(':'))
        .filter(|(name, _)| name.eq_ignore_ascii_case("Host"));
    if hosts.next()?.1.trim() != format!("127.0.0.1:{port}") || hosts.next().is_some() {
        return None;
    }
    Some(path)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_external_host_or_proxy_requests() {
        let ok = "GET / HTTP/1.1\r\nHost: 127.0.0.1:4567\r\n\r\n";
        assert_eq!(parse(ok.as_bytes(), 4567), Some("/"));
        for s in [
            ok.replace("GET", "POST"),
            ok.replace("127.0.0.1", "example.org"),
            ok.replace("Host", "Host: bad\r\nHost"),
        ] {
            assert_eq!(parse(s.as_bytes(), 4567), None)
        }
        assert_eq!(parse(ok.as_bytes(), 9999), None);
    }
}
