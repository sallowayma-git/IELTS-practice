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
    pub fn poll(&self, own: &str, peer: &str, found: &mut Vec<Ipv4Addr>) {
        while let Ok(event) = self.1.try_recv() {
            let ServiceEvent::ServiceResolved(service) = event else {
                continue;
            };
            if service.get_port() != PORT
                || service
                    .get_fullname()
                    .starts_with(&format!("evo-{}.", &own[..16]))
            {
                continue;
            }
            if !peer.is_empty()
                && !service
                    .get_fullname()
                    .starts_with(&format!("evo-{}.", &peer[..16]))
            {
                continue;
            }
            for ip in service.get_addresses_v4() {
                if ip.is_private() && !found.contains(&ip) && found.len() < 16 {
                    found.push(ip);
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
