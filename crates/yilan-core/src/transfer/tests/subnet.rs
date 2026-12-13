//! 子网单测：253 个候选、排除自身/.0/.255、非法 IP 空数组、分批 128。

use super::*;

fn local() -> Ipv4Addr {
    Ipv4Addr::new(192, 168, 1, 23)
}

#[test]
fn slash_24_yields_253_candidates() {
    let ips = candidates(local(), 24);
    assert_eq!(ips.len(), 253);
    assert!(!ips.contains(&local()));
    assert!(!ips.contains(&Ipv4Addr::new(192, 168, 1, 0)));
    assert!(!ips.contains(&Ipv4Addr::new(192, 168, 1, 255)));
    assert!(ips.contains(&Ipv4Addr::new(192, 168, 1, 1)));
    assert!(ips.contains(&Ipv4Addr::new(192, 168, 1, 254)));
    assert!(ips.iter().all(|ip| ip.octets()[..3] == [192, 168, 1]));
}

#[test]
fn edge_hosts_still_exclude_self() {
    for host in [1_u8, 2, 253, 254] {
        let ip = Ipv4Addr::new(10, 0, 0, host);
        let ips = candidates(ip, 24);
        assert_eq!(ips.len(), 253);
        assert!(!ips.contains(&ip));
    }
}

#[test]
fn invalid_input_and_prefix_return_empty() {
    assert!(candidates_from_str("999.1.1.1", 24).is_empty());
    assert!(candidates_from_str("not-an-ip", 24).is_empty());
    assert!(candidates_from_str("::1", 24).is_empty());
    assert!(candidates_from_str("10.0.0.5", 16).is_empty());
    assert!(candidates_from_str("10.0.0.5", 24).len() == 253);
    assert_eq!(parse_local(" 10.0.0.5 "), Some(Ipv4Addr::new(10, 0, 0, 5)));
}

#[test]
fn batching_is_128_per_batch() {
    let ips = candidates(local(), 24);
    let groups = batches(&ips);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].len(), 128);
    assert_eq!(groups[1].len(), 125);
    assert_eq!(groups[0][0], Ipv4Addr::new(192, 168, 1, 1));
    assert!(batches(&[]).is_empty());
    assert_eq!(batches_with(&ips[..128], 64).len(), 2);
    assert_eq!(batches_with(&ips[..10], 0).len(), 1);
}

#[test]
fn candidates_are_unique_and_sorted() {
    let ips = unique_candidates(local(), 24);
    let mut sorted = ips.clone();
    sorted.sort_unstable();
    assert_eq!(ips, sorted);
    let dedup: BTreeSet<Ipv4Addr> = ips.iter().copied().collect();
    assert_eq!(dedup.len(), 253);
}
