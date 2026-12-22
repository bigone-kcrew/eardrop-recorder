#[path = "../../rust-device/src/portal_dns.rs"]
mod portal_dns;

#[test]
fn directs_a_probe_to_the_ap_but_leaves_aaaa_empty() {
    let mut packet = [0; 512];
    let query = b"\x01\x02\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07captive\x05apple\x03com\x00\x00\x01\x00\x01";
    packet[..query.len()].copy_from_slice(query);
    let ap = [192, 168, 4, 1];
    let length = portal_dns::answer(&mut packet, query.len(), ap).unwrap();
    assert_eq!(&packet[..8], &[1, 2, 0x85, 0, 0, 1, 0, 1]);
    assert_eq!(&packet[length - 4..length], &ap);
    assert_eq!(&packet[12..query.len()], &query[12..]);

    packet[..query.len()].copy_from_slice(query);
    packet[query.len() - 3] = 28;
    assert_eq!(portal_dns::answer(&mut packet, query.len(), ap), Some(query.len()));
    assert_eq!(packet[7], 0);

    packet[..query.len()].copy_from_slice(query);
    assert_eq!(portal_dns::answer(&mut packet, query.len() - 1, ap), None);
    packet[12] = 0xc0;
    assert_eq!(portal_dns::answer(&mut packet, query.len(), ap), None);
}
