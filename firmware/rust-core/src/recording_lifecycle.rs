//! Recording resource ordering contract; mock only, no device integration.
//! Each failed acquisition must leave that resource unacquired. Buffers belong
//! outside task stacks. Task joins must establish that no task can touch any
//! file, codec, I2S or buffer before cleanup is allowed.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Step { Power, SpeakerOff, Stabilize, I2c, Codec, I2s, File, Buffers, Writer, Reader }
pub trait Hardware {
    type Error;
    fn acquire(&mut self, step:Step)->Result<(),Self::Error>;
    /// Stop and join the reader, then drain and join the writer. On failure,
    /// resources remain owned and must not be freed or powered down.
    fn stop_and_join(&mut self, reader:bool, writer:bool)->Result<(),Self::Error>;
    /// Release a successfully acquired resource. Implementations must make
    /// cleanup idempotent and report failures; do not mark WAV complete here.
    fn release(&mut self, step:Step)->Result<(),Self::Error>;
}
const ORDER:[Step;10]=[Step::Power,Step::SpeakerOff,Step::Stabilize,Step::I2c,Step::Codec,Step::I2s,Step::File,Step::Buffers,Step::Writer,Step::Reader];
#[derive(Debug,PartialEq,Eq)]
pub enum Error<E> { Acquire {step:Step,error:E}, Join(E), Release {step:Step,error:E} }
pub struct Lifecycle<H:Hardware> { hw:H, acquired:usize, tasks_joined:bool }
impl<H:Hardware> Lifecycle<H> {
    pub fn new(hw:H)->Self {Self{hw,acquired:0,tasks_joined:false}}
    pub fn start(&mut self)->Result<(),Error<H::Error>> {
        while self.acquired<ORDER.len() {
            let step=ORDER[self.acquired];
            self.hw.acquire(step).map_err(|error|Error::Acquire{step,error})?;
            self.acquired+=1;
        }
        Ok(())
    }
    /// Call after start failure too. If joining or releasing fails, retain the
    /// remaining ownership and retry cleanup; never free live task resources.
    pub fn cleanup(&mut self)->Result<(),Error<H::Error>> {
        if !self.tasks_joined && self.acquired>8 {
            self.hw.stop_and_join(self.acquired>9,true).map_err(Error::Join)?;
            self.tasks_joined=true;
        }
        while self.acquired>0 {
            let step=ORDER[self.acquired-1];
            self.hw.release(step).map_err(|error|Error::Release{step,error})?;
            self.acquired-=1;
        }
        self.tasks_joined=false; Ok(())
    }
    pub fn hardware(&self)->&H {&self.hw}
}
