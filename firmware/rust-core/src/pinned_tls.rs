//! Fail-closed session gate for a TLS adapter. No actual socket or TLS backend.
use crate::{pin_check, PinFailure};
/// Implementor owns the exact TLS session on which fingerprint was measured.
/// On drop it must close the session. No application data may be sent before
/// handing ownership to `verify`.
pub trait PeerSession {
    type Error;
    fn leaf_sha256(&self) -> Option<&str>;
    fn write(&mut self, data:&[u8])->Result<usize,Self::Error>;
}
pub struct Verified<S:PeerSession> { session:S }
/// If pin verification fails, the owned session is dropped immediately.
pub fn verify<S:PeerSession>(session:S, pin:&str)->Result<Verified<S>,PinFailure> {
    // Empty pins use the separate CA path and are never valid here.
    if pin.is_empty() {return Err(PinFailure::Invalid)}
    let result=pin_check(pin,session.leaf_sha256().unwrap_or(""));
    if result!=PinFailure::None {return Err(result)}
    Ok(Verified { session })
}
impl<S:PeerSession> Verified<S> {
    pub fn write(&mut self,data:&[u8])->Result<usize,S::Error> { self.session.write(data) }
}
