//! Feature-gated mockable recorder coordinator. Not called from device main.
//! Concrete I2C/I2S/PSRAM/FAT implementations and task spawning are pending.
#![allow(dead_code)]
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Phase {Power,Codec,I2s,Psram,File,Workers}
const PHASES:[Phase;6]=[Phase::Power,Phase::Codec,Phase::I2s,Phase::Psram,Phase::File,Phase::Workers];
/// Failed `open` must clean any partially acquired resources in that phase.
/// Worker stop must first drop its ring Producer and then join both workers.
/// Every blocking HAL operation must obey the supplied deadline independently.
pub trait Device {
    type Error;
    fn open(&mut self,phase:Phase,timeout_ms:u32)->Result<(),Self::Error>;
    fn stop_join(&mut self,timeout_ms:u32)->Result<(),Self::Error>;
    fn finalize_wav(&mut self,timeout_ms:u32)->Result<(),Self::Error>;
    fn close(&mut self,phase:Phase,timeout_ms:u32)->Result<(),Self::Error>;
}
#[derive(Debug,PartialEq,Eq)] pub enum Error<E>{Open(Phase,E),Join(E),Finalize(E),Close(Phase,E),AlreadyStarted}
pub struct Recorder<D:Device>{device:D,opened:usize,joined:bool,finalized:bool,started:bool,timeout_ms:u32}
impl<D:Device> Recorder<D> {
    pub fn new(device:D,timeout_ms:u32)->Self{Self{device,opened:0,joined:false,finalized:false,started:false,timeout_ms}}
    pub fn start(&mut self)->Result<(),Error<D::Error>>{
        if self.started {return Err(Error::AlreadyStarted)}
        self.started=true;
        while self.opened<PHASES.len(){let p=PHASES[self.opened];
            self.device.open(p,self.timeout_ms).map_err(|e|Error::Open(p,e))?;self.opened+=1;
        } Ok(())
    }
    /// On failure retain all remaining ownership; caller can retry cleanup.
    /// Never run cleanup by force after a failed join. On finalize failure the
    /// file and recovery marker remain intact and ownership is retained.
    pub fn stop(&mut self)->Result<(),Error<D::Error>>{
        if self.opened==PHASES.len() && !self.joined {
            self.device.stop_join(self.timeout_ms).map_err(Error::Join)?;self.joined=true;
        }
        if self.opened==PHASES.len() && !self.finalized {
            self.device.finalize_wav(self.timeout_ms).map_err(Error::Finalize)?;self.finalized=true;
        }
        while self.opened>0 {let p=PHASES[self.opened-1];self.device.close(p,self.timeout_ms).map_err(|e|Error::Close(p,e))?;self.opened-=1;}
        Ok(())
    }
    pub fn device(&self)->&D{&self.device}
}
