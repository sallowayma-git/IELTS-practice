//! Fixed, bounded protocol. Before mutual confirmation only certificates
//! and a protocol greeting cross the socket. Never expose generic IPC.
use super::Result;
use rustls::{
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    ClientConfig, RootCertStore, ServerConfig, StreamOwned,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::TcpStream,
    sync::Arc,
    time::Duration,
};

const MAX: usize = 16 * 1024 * 1024;
const NAME: &str = "sync.ielts-evo.local";
/// Builds speak the same protocol or not at all. Raise it whenever the bytes
/// on the wire change; the greeting is the first thing exchanged after TLS.
pub const PROTOCOL: u32 = 3;
pub trait Channel: Read + Write {}
impl<T: Read + Write> Channel for T {}

fn frame(s: &mut dyn Channel, data: &[u8]) -> Result<()> {
    if data.len() > MAX {
        return Err("frame limit".into());
    }
    s.write_all(&(data.len() as u32).to_be_bytes())?;
    s.write_all(data)?;
    s.flush()?;
    Ok(())
}
fn read_frame(s: &mut dyn Channel, limit: usize) -> Result<Vec<u8>> {
    let mut len = [0; 4];
    s.read_exact(&mut len)?;
    let size = u32::from_be_bytes(len) as usize;
    if size > limit {
        return Err("frame limit".into());
    }
    let mut data = vec![0; size];
    s.read_exact(&mut data)?;
    Ok(data)
}
pub fn send<T: Serialize>(s: &mut dyn Channel, data: &T) -> Result<()> {
    frame(s, &serde_json::to_vec(data)?)
}
pub fn recv<T: DeserializeOwned>(s: &mut dyn Channel) -> Result<T> {
    Ok(serde_json::from_slice(&read_frame(s, MAX)?)?)
}
pub fn exchange<T: Serialize + DeserializeOwned>(
    s: &mut dyn Channel,
    client: bool,
    data: &T,
) -> Result<T> {
    if client {
        send(s, data)?;
        recv(s)
    } else {
        let other = recv(s)?;
        send(s, data)?;
        Ok(other)
    }
}

#[derive(Serialize, Deserialize)]
pub struct Identity {
    cert: String,
    key: String,
}
impl Identity {
    pub(super) fn signer(&self) -> Result<ring::signature::Ed25519KeyPair> {
        let mut hash = Sha256::new();
        hash.update(b"IELTS EVO device origin v2");
        hash.update(hex::decode(&self.key)?);
        ring::signature::Ed25519KeyPair::from_seed_unchecked(&hash.finalize())
            .map_err(|_| "signing key".into())
    }
    pub fn new() -> Result<Self> {
        let pair = rcgen::generate_simple_self_signed(vec![NAME.to_owned()])?;
        Ok(Self {
            cert: hex::encode(pair.cert.der()),
            key: hex::encode(pair.signing_key.serialize_der()),
        })
    }
    pub fn id(&self) -> String {
        hex::encode(Sha256::digest(self.cert.as_bytes()))
    }

    pub fn connect(
        &self,
        socket: TcpStream,
        client: bool,
        pin: &str,
    ) -> Result<(Box<dyn Channel>, String)> {
        self.connect_as(socket, client, pin, PROTOCOL)
    }
    pub(super) fn connect_as(
        &self,
        mut socket: TcpStream,
        client: bool,
        pin: &str,
        protocol: u32,
    ) -> Result<(Box<dyn Channel>, String)> {
        // Windows can inherit nonblocking mode from the polling listener.
        socket.set_nonblocking(false)?;
        socket.set_read_timeout(Some(Duration::from_secs(30)))?;
        socket.set_write_timeout(Some(Duration::from_secs(10)))?;
        socket.set_nodelay(true)?;
        let cert = hex::decode(&self.cert)?;
        let key = PrivatePkcs8KeyDer::from(hex::decode(&self.key)?).into();
        frame(&mut socket, &cert)?;
        let remote = read_frame(&mut socket, 2048)?;
        let id = hex::encode(Sha256::digest(hex::encode(&remote).as_bytes()));
        if id == self.id() || (!pin.is_empty() && id != pin) {
            return Err("peer mismatch".into());
        }
        let mut roots = RootCertStore::empty();
        roots.add(CertificateDer::from(remote.clone()))?;
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let chain = vec![CertificateDer::from(cert)];
        let mut stream: Box<dyn Channel> = if client {
            let config = ClientConfig::builder_with_provider(provider)
                .with_protocol_versions(&[&rustls::version::TLS13])?
                .with_root_certificates(roots)
                .with_client_auth_cert(chain, key)?;
            let mut tls = rustls::ClientConnection::new(Arc::new(config), NAME.try_into()?)?;
            tls.complete_io(&mut socket)?;
            if tls
                .peer_certificates()
                .and_then(|c| c.first())
                .map(|d| d.as_ref())
                != Some(remote.as_slice())
            {
                return Err("wrong leaf".into());
            }
            Box::new(StreamOwned::new(tls, socket))
        } else {
            let verifier = rustls::server::WebPkiClientVerifier::builder_with_provider(
                Arc::new(roots),
                provider.clone(),
            )
            .build()?;
            let config = ServerConfig::builder_with_provider(provider)
                .with_protocol_versions(&[&rustls::version::TLS13])?
                .with_client_cert_verifier(verifier)
                .with_single_cert(chain, key)?;
            let mut tls = rustls::ServerConnection::new(Arc::new(config))?;
            tls.complete_io(&mut socket)?;
            if tls
                .peer_certificates()
                .and_then(|c| c.first())
                .map(|d| d.as_ref())
                != Some(remote.as_slice())
            {
                return Err("wrong leaf".into());
            }
            Box::new(StreamOwned::new(tls, socket))
        };
        let hello = format!("evo-sync/{protocol}");
        if exchange(&mut *stream, client, &hello)? != hello {
            return Err("protocol mismatch".into());
        }
        Ok((stream, id))
    }
}
