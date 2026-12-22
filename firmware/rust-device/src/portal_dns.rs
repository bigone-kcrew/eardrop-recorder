//! Answer captive network probes on the recorder's temporary access point.

pub fn answer(packet: &mut [u8], received: usize, address: [u8; 4]) -> Option<usize> {
    let query = packet.get(..received)?;
    if query.len() < 17 || query[2] & 0xf8 != 0 || query[4..6] != [0, 1] {
        return None;
    }
    let mut end = 12;
    loop {
        let length = usize::from(*query.get(end)?);
        end += 1;
        if length == 0 { break; }
        if length > 63 { return None; }
        end += length;
        if end > 267 { return None; }
    }
    let question = query.get(end..end + 4)?;
    let is_address = question == [0, 1, 0, 1];
    let question_end = end + 4;
    // Return an empty successful answer for AAAA and other record types.
    let answer_end = question_end + if is_address { 16 } else { 0 };
    if answer_end > packet.len() { return None; }
    let flags = 0x84 | (packet[2] & 1);
    packet[2..4].copy_from_slice(&[flags, 0]);
    packet[6..12].copy_from_slice(&[0, u8::from(is_address), 0, 0, 0, 0]);
    if is_address {
        packet[question_end..answer_end - 4].copy_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 0, 0, 4]);
        packet[answer_end - 4..answer_end].copy_from_slice(&address);
    }
    Some(answer_end)
}
