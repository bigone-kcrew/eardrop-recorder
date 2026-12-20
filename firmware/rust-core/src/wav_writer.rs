//! WAV writer contract for a single SD writer task. No hardware access.
use crate::wav_header;
pub trait File {
    type Error;
    /// Must reject partial writes rather than reporting success.
    fn write_all(&mut self, data:&[u8])->Result<(),Self::Error>;
    fn seek(&mut self, offset:u64)->Result<(),Self::Error>;
    /// Must flush data and request durable filesystem sync; hardware power
    /// loss guarantees depend on FAT/SD hardware and cannot be assumed.
    fn sync(&mut self)->Result<(),Self::Error>;
}
#[derive(Debug,PartialEq,Eq)] pub enum Error<E>{Io(E),InvalidRate,Unaligned,TooLarge,Failed}
pub struct Writer<F:File>{file:F,rate:u32,bytes:u32,failed:bool}
impl<F:File> Writer<F>{
    /// The file must have been exclusively created; never truncate an existing file.
    pub fn new(mut file:F,rate:u32)->Result<Self,Error<F::Error>>{
        if rate==0 || rate>u32::MAX/2{return Err(Error::InvalidRate)}
        file.write_all(&wav_header(rate,0)).map_err(Error::Io)?;
        file.sync().map_err(Error::Io)?;
        Ok(Self{file,rate,bytes:0,failed:false})
    }
    pub fn write(&mut self,pcm:&[u8])->Result<(),Error<F::Error>> {
        if self.failed{return Err(Error::Failed)}
        if pcm.len()%2!=0{return Err(Error::Unaligned)}
        let n=u32::try_from(pcm.len()).map_err(|_|Error::TooLarge)?;
        let next=self.bytes.checked_add(n).filter(|n|*n<=u32::MAX-36).ok_or(Error::TooLarge)?;
        if let Err(e)=self.file.write_all(pcm){self.failed=true;return Err(Error::Io(e))}
        self.bytes=next;Ok(())
    }
    pub fn checkpoint(&mut self)->Result<(),Error<F::Error>>{
        if self.failed{return Err(Error::Failed)}
        let update=self.file.sync().and_then(|()|self.file.seek(0))
            .and_then(|()|self.file.write_all(&wav_header(self.rate,self.bytes)))
            .and_then(|()|self.file.sync()).and_then(|()|self.file.seek(44+u64::from(self.bytes)));
        if let Err(e)=update{self.failed=true;return Err(Error::Io(e))}Ok(())
    }
    pub fn finish(&mut self)->Result<u32,Error<F::Error>>{self.checkpoint()?;Ok(self.bytes)}
    /// Always retain the file after failure for diagnosis/recovery.
    pub fn into_inner(self)->F{self.file}
}
