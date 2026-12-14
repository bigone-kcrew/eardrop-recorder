//! Bounded single-producer/single-consumer byte ring. No device integration.
//! One reader owns Producer and one writer owns Consumer; split borrows the
//! backing buffer exclusively for the ring's lifetime. SD I/O happens only
//! after pop copies data out, and never while accessing the ring's memory.
use core::{marker::PhantomData, ptr::NonNull, sync::atomic::{AtomicBool,AtomicUsize,Ordering}};

pub struct Ring<'a> {
    data:NonNull<u8>, cap:usize, read:AtomicUsize, write:AtomicUsize,
    closed:AtomicBool, split:bool, _memory:PhantomData<&'a mut [u8]>,
}
// SAFETY: split requires &mut self and yields exactly one non-clonable producer
// and consumer. Each writes disjoint slots and publishes via Release/Acquire.
unsafe impl Sync for Ring<'_> {}
pub struct Producer<'r,'a> { ring:&'r Ring<'a>, dropped:u64 }
pub struct Consumer<'r,'a> { ring:&'r Ring<'a> }
impl<'a> Ring<'a> {
    pub fn new(buffer:&'a mut [u8])->Option<Self> {
        if !buffer.len().is_power_of_two() || buffer.len()>isize::MAX as usize {return None}
        Some(Self{data:NonNull::new(buffer.as_mut_ptr())?,cap:buffer.len(),read:AtomicUsize::new(0),write:AtomicUsize::new(0),closed:AtomicBool::new(false),split:false,_memory:PhantomData})
    }
    pub fn split(&mut self)->Option<(Producer<'_,'a>,Consumer<'_,'a>)> {
        if self.split {return None}
        self.split=true;
        let ring=&*self; Some((Producer{ring,dropped:0},Consumer{ring}))
    }
}
impl Producer<'_,'_> {
    /// All-or-nothing, matching recorder block-drop behavior.
    pub fn push(&mut self,block:&[u8])->bool {
        let r=self.ring.read.load(Ordering::Acquire);let w=self.ring.write.load(Ordering::Relaxed);
        let used=w.wrapping_sub(r);
        if block.len()>self.ring.cap-used {self.dropped=self.dropped.saturating_add(block.len() as u64);return false}
        let pos=w%self.ring.cap;let first=block.len().min(self.ring.cap-pos);
        // SAFETY: the free ranges are producer-exclusive until the Release.
        unsafe {core::ptr::copy_nonoverlapping(block.as_ptr(),self.ring.data.as_ptr().add(pos),first);
          core::ptr::copy_nonoverlapping(block.as_ptr().add(first),self.ring.data.as_ptr(),block.len()-first);}
        self.ring.write.store(w.wrapping_add(block.len()),Ordering::Release);true
    }
    pub fn dropped_bytes(&self)->u64 {self.dropped}
}
impl Drop for Producer<'_,'_> {fn drop(&mut self){self.ring.closed.store(true,Ordering::Release)}}
impl Consumer<'_,'_> {
    pub fn pop(&mut self,out:&mut [u8])->usize {
        let r=self.ring.read.load(Ordering::Relaxed);let w=self.ring.write.load(Ordering::Acquire);
        let n=out.len().min(w.wrapping_sub(r));let pos=r%self.ring.cap;let first=n.min(self.ring.cap-pos);
        // SAFETY: unread ranges are consumer-exclusive until the Release.
        unsafe {core::ptr::copy_nonoverlapping(self.ring.data.as_ptr().add(pos),out.as_mut_ptr(),first);
          core::ptr::copy_nonoverlapping(self.ring.data.as_ptr(),out.as_mut_ptr().add(first),n-first);}
        self.ring.read.store(r.wrapping_add(n),Ordering::Release);n
    }
    pub fn is_drained(&self)->bool {
        self.ring.closed.load(Ordering::Acquire) && self.ring.read.load(Ordering::Relaxed)==self.ring.write.load(Ordering::Acquire)
    }
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn counter_wrap_preserves_positions() {
        let mut storage=[0;8];let mut ring=Ring::new(&mut storage).unwrap();
        ring.read.store(usize::MAX-1,Ordering::Relaxed);ring.write.store(usize::MAX-1,Ordering::Relaxed);
        let(mut p,mut c)=ring.split().unwrap();assert!(p.push(&[1,2,3,4]));
        let mut b=[0;4];assert_eq!(c.pop(&mut b),4);assert_eq!(b,[1,2,3,4]);
    }
}
