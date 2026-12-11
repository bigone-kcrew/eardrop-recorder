use eardrop_firmware_core::audio_ring::Ring;
use std::{thread,time::Duration};
#[test] fn wrap_drop_and_closed_drain() {
 let mut bytes=[0;8];let mut ring=Ring::new(&mut bytes).unwrap();let(mut p,mut c)=ring.split().unwrap();
 assert!(p.push(&[1,2,3,4,5,6]));assert!(!p.push(&[7,8,9,10]));assert_eq!(p.dropped_bytes(),4);
 let mut first=[0;4];assert_eq!(c.pop(&mut first),4);assert_eq!(first,[1,2,3,4]);
 assert!(p.push(&[7,8,9,10]));drop(p);assert!(!c.is_drained());let mut all=[0;8];let n=c.pop(&mut all);
 assert_eq!(&all[..n],&[5,6,7,8,9,10]);assert!(c.is_drained());
}
#[test] fn concurrent_slow_writer_never_blocks_producer_and_counts_overflow() {
 let mut bytes=[0;64];let mut ring=Ring::new(&mut bytes).unwrap();let(mut p,mut c)=ring.split().unwrap();
 for _ in 0..8 {assert!(p.push(&[0x5a;8]));}
 assert!(!p.push(&[0x5a;8]));assert_eq!(p.dropped_bytes(),8);
 thread::scope(|s| {
  let producer=s.spawn(move||{for _ in 9..10_000 {p.push(&[0x5a;8]);}p.dropped_bytes()});
  let consumer=s.spawn(move||{let mut total=0;let mut out=[0;16];loop {let n=c.pop(&mut out);assert!(out[..n].iter().all(|b|*b==0x5a));total+=n;if c.is_drained(){break}thread::sleep(Duration::from_micros(20));}total});
  let dropped=producer.join().unwrap();let received=consumer.join().unwrap();assert_eq!(received as u64+dropped,80_000);
 });
}
#[test] fn ordering_survives_wrap_under_concurrency() {
 let mut bytes=[0;128];let mut ring=Ring::new(&mut bytes).unwrap();let(mut p,mut c)=ring.split().unwrap();
 thread::scope(|s|{
  let reader=s.spawn(move||{for i in 0..20_000u32 {let b=i.to_le_bytes();while !p.push(&b){thread::yield_now()}}});
  let writer=s.spawn(move||{let mut pending=Vec::new();let mut out=[0;19];while !c.is_drained(){let n=c.pop(&mut out);pending.extend_from_slice(&out[..n]);thread::yield_now()}pending});
  reader.join().unwrap();let bytes=writer.join().unwrap();let got:Vec<u32>=bytes.chunks_exact(4).map(|b|u32::from_le_bytes(b.try_into().unwrap())).collect();assert_eq!(got,(0..20_000).collect::<Vec<_>>());
 });
}
#[test] fn writer_drains_before_flushing() {
 use std::io::Write;
 #[derive(Default)] struct SlowFile {bytes:Vec<u8>,flushed:bool}
 impl Write for SlowFile {fn write(&mut self,b:&[u8])->std::io::Result<usize>{thread::sleep(Duration::from_micros(10));self.bytes.extend_from_slice(b);Ok(b.len())}fn flush(&mut self)->std::io::Result<()>{self.flushed=true;Ok(())}}
 let mut bytes=[0;16];let mut ring=Ring::new(&mut bytes).unwrap();let(mut p,mut c)=ring.split().unwrap();
 assert!(p.push(&[1,2,3,4,5,6]));drop(p);let mut file=SlowFile::default();let mut scratch=[0;4];
 while !c.is_drained(){let n=c.pop(&mut scratch);file.write_all(&scratch[..n]).unwrap()}
 file.flush().unwrap();assert_eq!(file.bytes,[1,2,3,4,5,6]);assert!(file.flushed);
}
