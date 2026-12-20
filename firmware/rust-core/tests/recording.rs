use eardrop_firmware_core::{recording::{Session, Sink, Error, recover_header}, wav_header};
#[derive(Default)] struct Memory { bytes: Vec<u8>, pos: usize, fail_after_header: bool }
impl Sink for Memory {
    type Error = &'static str;
    fn write_all(&mut self, data:&[u8])->Result<(),Self::Error>{
        if self.fail_after_header && self.pos >= 44 { return Err("disk"); }
        let end=self.pos+data.len(); if self.bytes.len()<end { self.bytes.resize(end,0); }
        self.bytes[self.pos..end].copy_from_slice(data); self.pos=end; Ok(())
    }
    fn seek(&mut self, offset:u64)->Result<(),Self::Error>{ self.pos=offset as usize; Ok(()) }
    fn flush(&mut self)->Result<(),Self::Error>{ Ok(()) }
}
#[test] fn golden_wav_ring_wrap_and_stop_drain() {
    let mut ring=[0;8]; let mut scratch=[0;4];
    let mut s=Session::start(Memory::default(),&mut ring,&mut scratch,16000).unwrap();
    s.push(&[1,2,3,4,5,6]).unwrap(); s.write_pending(false).unwrap();
    s.push(&[7,8,9,10,11,12]).unwrap();
    let (file, info)=s.finish().unwrap();
    let mut expected=wav_header(16000,12).to_vec(); expected.extend(1..=12);
    assert_eq!(file.bytes,expected); assert_eq!(info.bytes,12); assert_eq!(info.dropped_bytes,0);
}
#[test] fn overflow_drops_whole_block_and_incomplete_sample_rejected() {
    let mut ring=[0;4]; let mut scratch=[0;4]; let mut s=Session::start(Memory::default(),&mut ring,&mut scratch,16000).unwrap();
    s.push(&[1,2,3,4]).unwrap(); s.push(&[5,6]).unwrap(); assert_eq!(s.push(&[7]),Err(Error::Unaligned));
    let (_, info)=s.finish().unwrap(); assert_eq!(info.bytes,4); assert_eq!(info.dropped_bytes,2);
}
#[test] fn disk_failure_stops_and_preserves_placeholder_for_recovery() {
    let mut ring=[0;4]; let mut scratch=[0;4];
    let mut s=Session::start(Memory { fail_after_header:true, ..Default::default() },&mut ring,&mut scratch,16000).unwrap();
    s.push(&[1,2,3,4]).unwrap();
    assert_eq!(s.write_pending(false),Err(Error::Io("disk")));
    assert_eq!(s.push(&[5,6]),Err(Error::Stopped));
    let file=s.into_sink(); assert_eq!(file.bytes,wav_header(16000,0));
}
#[test] fn power_loss_recovers_unfinished_header_and_keeps_checkpoint_semantics() {
    let h=wav_header(16000,0); let (fixed, info)=recover_header(&h,49).unwrap();
    assert_eq!(info.data_bytes,4); assert_eq!(fixed,wav_header(16000,4));
    let h=wav_header(16000,2); assert_eq!(recover_header(&h,50).unwrap().1.data_bytes,2);
    assert!(recover_header(&[0;44],44).is_none());
}
#[test] fn interrupted_candidate_preserves_stale_tail_only_when_file_is_identified() {
    use eardrop_firmware_core::recording::{interrupted_recovery_candidate as candidate, RecoveryError};
    let h=wav_header(16000,2);
    assert_eq!(candidate(&h,50,false),Err(RecoveryError::UnverifiedOwnership));
    let (fixed,info)=candidate(&h,50,true).unwrap();
    assert_eq!(info.data_bytes,6); assert_eq!(fixed,wav_header(16000,6));
    assert_eq!(candidate(&h,49,true).unwrap().1.data_bytes,4);
}
#[test] fn interrupted_candidate_rejects_noncanonical_and_oversized_files() {
    use eardrop_firmware_core::recording::{interrupted_recovery_candidate as candidate, RecoveryError};
    let mut h=wav_header(16000,0);
    h[22]=2; assert_eq!(candidate(&h,48,true),Err(RecoveryError::InvalidFormat));
    h=wav_header(0,0); assert_eq!(candidate(&h,48,true),Err(RecoveryError::InvalidFormat));
    h=wav_header(16000,0); h[28]=1; assert_eq!(candidate(&h,48,true),Err(RecoveryError::InvalidFormat));
    h=wav_header(16000,0);
    assert_eq!(candidate(&h,43,true),Err(RecoveryError::InvalidSize));
    assert_eq!(candidate(&h,u32::MAX as u64+44,true),Err(RecoveryError::InvalidSize));
}

use eardrop_firmware_core::recording::{MarkedSession, MarkedSink};
use std::{cell::RefCell, rc::Rc};
#[derive(Default, Debug)] struct SharedDisk { bytes: Vec<u8>, pos: usize, marker: bool, fail_at: Option<usize>, operations: usize }
#[derive(Clone)] struct Disk(Rc<RefCell<SharedDisk>>);
impl Disk {
    fn op(&self) -> Result<(), &'static str> {
        let mut d=self.0.borrow_mut(); d.operations+=1;
        if d.fail_at == Some(d.operations) { Err("power loss") } else { Ok(()) }
    }
}
impl Sink for Disk {
    type Error=&'static str;
    fn write_all(&mut self,b:&[u8])->Result<(),Self::Error>{
        self.op()?; let mut d=self.0.borrow_mut(); let start=d.pos; let end=start+b.len();
        if d.bytes.len()<end { d.bytes.resize(end,0); } d.bytes[start..end].copy_from_slice(b); d.pos=end; Ok(())
    }
    fn seek(&mut self,p:u64)->Result<(),Self::Error>{self.op()?;self.0.borrow_mut().pos=p as usize;Ok(())}
    fn flush(&mut self)->Result<(),Self::Error>{self.op()}
}
impl MarkedSink for Disk {
    fn create_marker_atomic(&mut self)->Result<(),Self::Error>{ self.op()?; self.0.borrow_mut().marker=true; Ok(()) }
    fn remove_marker_durable(&mut self)->Result<(),Self::Error>{ self.op()?; self.0.borrow_mut().marker=false; Ok(()) }
}
#[test] fn marker_survives_every_failed_storage_operation_until_final_flush() {
    for fail_at in 1..=9 {
        let state=Rc::new(RefCell::new(SharedDisk { fail_at:Some(fail_at),..Default::default() }));
        let disk=Disk(state.clone()); let mut ring=[0;4]; let mut scratch=[0;4];
        let result=MarkedSession::start(disk,&mut ring,&mut scratch,16000).and_then(|mut s| {
            s.push(&[1,2,3,4])?; s.write_pending(false)?; s.finish().map(|_|())
        });
        assert!(result.is_err(), "operation {fail_at}");
        let state=state.borrow();
        assert_eq!(state.marker, fail_at != 1, "operation {fail_at}");
        if fail_at > 2 { assert!(state.bytes.len() >= 44); }
    }
}
#[test] fn marker_removed_only_after_complete_wav() {
    let state=Rc::new(RefCell::new(SharedDisk::default())); let disk=Disk(state.clone());
    let mut ring=[0;4]; let mut scratch=[0;4];
    let mut s=MarkedSession::start(disk,&mut ring,&mut scratch,16000).unwrap();
    assert!(state.borrow().marker); s.push(&[1,2,3,4]).unwrap(); s.finish().unwrap_or_else(|_| panic!("finish"));
    let disk=state.borrow(); assert!(!disk.marker); assert_eq!(&disk.bytes[..44],&wav_header(16000,4));
    assert_eq!(&disk.bytes[44..],&[1,2,3,4]);
}
