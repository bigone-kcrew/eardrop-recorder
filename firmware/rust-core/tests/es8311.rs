use eardrop_firmware_core::es8311::{initialize, CodecError, RegisterIo};

#[derive(Debug, PartialEq, Eq)]
enum Op { Read(u8), Write(u8, u8), Delay(u32) }
struct Mock { regs: [u8; 256], ops: Vec<Op>, fail_at: Option<usize> }
impl Default for Mock {
    fn default() -> Self {
        let mut regs = [0; 256];
        regs[2] = 0xab; regs[6] = 0xe5; regs[7] = 0xfe;
        Self { regs, ops: Vec::new(), fail_at: None }
    }
}
impl Mock {
    fn log(&mut self, op: Op) -> Result<(), &'static str> {
        self.ops.push(op);
        if self.fail_at == Some(self.ops.len()) { Err("io") } else { Ok(()) }
    }
}
impl RegisterIo for Mock {
    type Error = &'static str;
    fn read(&mut self, reg: u8) -> Result<u8, Self::Error> { self.log(Op::Read(reg))?; Ok(self.regs[reg as usize]) }
    fn write(&mut self, reg: u8, value: u8) -> Result<(), Self::Error> { self.log(Op::Write(reg, value))?; self.regs[reg as usize] = value; Ok(()) }
    fn delay_ms(&mut self, ms: u32) -> Result<(), Self::Error> { self.log(Op::Delay(ms)) }
}

#[test]
fn initialization_trace_matches_existing_16khz_analog_mic() {
    use Op::{Delay as D, Read as R, Write as W};
    let mut io = Mock::default();
    assert_eq!(initialize(&mut io, 16000, 36), Ok(()));
    assert_eq!(io.ops, vec![W(0,0x1f),D(20),W(0,0),W(0,0x80),W(1,0x3f),R(6),W(6,0xc5),
        R(2),W(2,3),W(3,0x10),W(4,0x10),W(5,0),R(6),W(6,0xc3),R(7),W(7,0xc0),W(8,0xff),
        R(0),W(0,0x80),W(9,0x0c),W(10,0x0c),W(13,1),W(14,2),W(18,0),W(19,0x10),
        W(28,0x6a),W(55,8),W(23,0xc8),W(20,0x1a),W(22,6)]);
}
#[test]
fn supported_rates_and_clamped_gain() {
    for rate in [16000, 32000, 48000] {
        let mut io = Mock::default();
        assert_eq!(initialize(&mut io, rate, 100), Ok(()));
        assert_eq!(io.regs[22], 7);
    }
    let mut io = Mock::default();
    assert_eq!(initialize(&mut io, 44100, 36), Err(CodecError::UnsupportedRate));
    assert!(io.ops.is_empty());
}
#[test]
fn io_failure_stops_sequence() {
    for at in 1..=30 {
        let mut io = Mock { fail_at: Some(at), ..Default::default() };
        assert_eq!(initialize(&mut io, 16000, 36), Err(CodecError::Io("io")));
        assert_eq!(io.ops.len(), at);
    }
}
