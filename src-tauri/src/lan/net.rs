//! Which of this machine's addresses a tablet can most likely reach.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub name: String,
    pub ip: Ipv4Addr,
}

/// Adapters named like these are rarely the Wi-Fi the tablet sits on: ranked last, not hidden.
const VIRTUAL_CONTAINS: &[&str] = &[
    "vethernet", "vmware", "vmnet", "virtualbox", "vbox", "hyper-v", "wsl", "tailscale",
    "zerotier", "hamachi", "npcap", "vpn", "wireguard", "clash", "loopback", "teredo", "isatap",
];
const VIRTUAL_PREFIX: &[&str] = &["docker", "veth", "br-", "virbr", "tun", "tap", "utun", "wg", "bridge"];

fn is_virtual(name: &str) -> bool {
    let name = name.to_lowercase();
    VIRTUAL_CONTAINS.iter().any(|part| name.contains(part))
        || VIRTUAL_PREFIX.iter().any(|part| name.starts_with(part))
}

fn is_usable(ip: Ipv4Addr) -> bool {
    !(ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast())
}

/// The address the OS would use to reach the internet. UDP connect sends nothing.
fn default_route_ip() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    }
}

/// Usable addresses, best guess first: real adapters before virtual ones,
/// the default route first, then private ranges before anything else.
pub(crate) fn rank(found: Vec<Candidate>, default_route: Option<Ipv4Addr>) -> Vec<Candidate> {
    let mut list: Vec<Candidate> = Vec::new();
    for candidate in found.into_iter().filter(|c| is_usable(c.ip)) {
        if !list.iter().any(|seen| seen.ip == candidate.ip) {
            list.push(candidate);
        }
    }
    list.sort_by_key(|c| (is_virtual(&c.name), Some(c.ip) != default_route, !c.ip.is_private()));
    list
}

pub(crate) fn local_addresses() -> Vec<Candidate> {
    let found = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| match interface.ip() {
            IpAddr::V4(ip) => Some(Candidate { name: interface.name, ip }),
            IpAddr::V6(_) => None,
        })
        .collect();
    rank(found, default_route_ip())
}
