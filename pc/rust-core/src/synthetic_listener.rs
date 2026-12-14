//! Bounded TLS listener shared by explicitly enabled preview and fixture entry points.
use crate::{http::serve_http, receiver::Receiver};
use std::{io::{self, Read, Write}, net::{SocketAddr, TcpListener, TcpStream}, sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}}, thread::{self, JoinHandle}, time::{Duration, Instant}};

struct DeadlineStream { socket: TcpStream, deadline: Instant }
impl DeadlineStream {
    fn remaining(&self) -> io::Result<Duration> {
        self.deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "request deadline"))
    }
}
impl Read for DeadlineStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.socket.set_read_timeout(Some(self.remaining()?))?;
        self.socket.read(buf)
    }
}
impl Write for DeadlineStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.socket.set_write_timeout(Some(self.remaining()?))?;
        self.socket.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.socket.set_write_timeout(Some(self.remaining()?))?;
        self.socket.flush()
    }
}
struct Active(Arc<AtomicUsize>);
impl Drop for Active { fn drop(&mut self) { self.0.fetch_sub(1, Ordering::SeqCst); } }

pub struct Listener { pub address: SocketAddr, stopping: Arc<AtomicBool>, thread: Option<JoinHandle<()>> }
impl Listener {
    /// Binds only IPv4 loopback on an ephemeral port and never touches real data.
    #[cfg(feature = "synthetic-receiver-tests")]
    pub fn start(receiver: Arc<Receiver>, tls: Arc<rustls::ServerConfig>, max_connections: usize, timeout: Duration) -> io::Result<Self> {
        Self::bind(receiver, tls, SocketAddr::from(([127,0,0,1], 0)), max_connections, timeout)
    }

    pub(crate) fn bind(receiver: Arc<Receiver>, tls: Arc<rustls::ServerConfig>, bind: SocketAddr, max_connections: usize, timeout: Duration) -> io::Result<Self> {
        if max_connections == 0 || timeout.is_zero() || timeout > Duration::from_secs(60) { return Err(io::ErrorKind::InvalidInput.into()); }
        let listener = TcpListener::bind(bind)?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let stopping = Arc::new(AtomicBool::new(false));
        let shutdown = stopping.clone();
        let thread = thread::spawn(move || {
            let active = Arc::new(AtomicUsize::new(0));
            let mut workers: Vec<JoinHandle<()>> = Vec::new();
            while !shutdown.load(Ordering::SeqCst) {
                workers.retain(|worker| !worker.is_finished());
                match listener.accept() {
                    Ok((socket, peer)) if accepts_peer(bind, peer) => {
                        // Windows may inherit the listener's nonblocking mode.
                        if socket.set_nonblocking(false).is_err() { continue; }
                        let accepted = loop {
                            let n = active.load(Ordering::SeqCst);
                            if n >= max_connections { break false; }
                            if active.compare_exchange_weak(n, n + 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() { break true; }
                        };
                        if !accepted { drop(socket); continue; }
                        let lease = Active(active.clone());
                        let receiver = receiver.clone(); let tls = tls.clone();
                        let deadline = Instant::now() + timeout;
                        workers.push(thread::spawn(move || {
                            let _lease = lease;
                            let connection = match rustls::ServerConnection::new(tls) { Ok(v) => v, Err(_) => return };
                            let mut stream = rustls::StreamOwned::new(connection, DeadlineStream { socket, deadline });
                            if serve_http(&mut stream, &receiver).is_ok() {
                                stream.conn.send_close_notify(); let _ = stream.flush();
                            }
                        }));
                    }
                    Ok((socket, _)) => drop(socket),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(10)),
                    Err(_) => break,
                }
            }
            for worker in workers { let _ = worker.join(); }
        });
        Ok(Self { address, stopping, thread: Some(thread) })
    }
    pub fn shutdown(mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() { let _ = thread.join(); }
    }
}
impl Drop for Listener {
    fn drop(&mut self) { self.stopping.store(true, Ordering::SeqCst); if let Some(thread) = self.thread.take() { let _ = thread.join(); } }
}

fn accepts_peer(bind: SocketAddr, peer: SocketAddr) -> bool {
    if bind.ip().is_loopback() { return peer.ip().is_loopback(); }
    matches!(peer.ip(), std::net::IpAddr::V4(ip) if ip.is_private() || ip.is_link_local())
}


#[cfg(test)]
mod address_tests {
    use super::*;
    #[test]
    fn loopback_and_lan_sockets_only_accept_their_expected_peers() {
        let loopback = "127.0.0.1:4000".parse().unwrap();
        let selected = "192.168.1.12:4000".parse().unwrap();
        assert!(accepts_peer(loopback, loopback));
        assert!(!accepts_peer(loopback, selected));
        assert!(accepts_peer(selected, "10.1.2.3:3000".parse().unwrap()));
        assert!(accepts_peer(selected, "169.254.1.5:3000".parse().unwrap()));
        assert!(!accepts_peer(selected, "8.8.8.8:3000".parse().unwrap()));
    }
}
