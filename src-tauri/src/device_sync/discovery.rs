use super::Result;
use mdns_sd::{Receiver, ServiceDaemon, ServiceEvent, ServiceInfo};
use std::net::{Ipv4Addr, SocketAddrV4};

const SERVICE: &str = "_ielts-evo._tcp.local.";
pub const PORT: u16 = 47831;
pub fn addresses() -> Vec<Ipv4Addr> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.ip() {
            std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip),
            _ => None,
        })
        .collect()
}

pub struct Discovery(ServiceDaemon, Receiver<ServiceEvent>);
impl Discovery {
    pub fn new(id: &str) -> Result<Self> {
        let daemon = ServiceDaemon::new()?;
        let name = format!("evo-{}", &id[..16]);
        let service = ServiceInfo::new(SERVICE, &name, &format!("{name}.local."), "", PORT, None)?
            .enable_addr_auto();
        daemon.register(service)?;
        let events = daemon.browse(SERVICE)?;
        Ok(Self(daemon, events))
    }
    pub fn poll(&self, own: &str, mut found: impl FnMut(&str, Ipv4Addr)) {
        while let Ok(event) = self.1.try_recv() {
            let ServiceEvent::ServiceResolved(service) = event else { continue };
            let Some(prefix) = service.get_fullname().strip_prefix("evo-")
                .and_then(|s| s.split_once('.')).map(|(id, _)| id) else { continue };
            if service.get_port() != PORT || prefix.len() != 16
                || !prefix.bytes().all(|c| c.is_ascii_hexdigit()) || own.starts_with(prefix) {
                continue;
            }
            for ip in service.get_addresses_v4() {
                if ip.is_private() {
                    found(prefix, ip);
                }
            }
        }
    }
}
impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.0.shutdown();
    }
}
pub fn addr(ip: Ipv4Addr) -> SocketAddrV4 {
    SocketAddrV4::new(ip, PORT)
}
