//! What the desktop UI shows: the `lan_status` payload.

use qrcode::render::svg;
use qrcode::QrCode;
use serde::Serialize;

use super::auth::lock;
use super::net;
use super::shared::Shared;

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanStatus {
    pub running: bool,
    pub port: Option<u16>,
    pub pairing_code: Option<String>,
    pub pending_pair_id: Option<String>,
    pub addresses: Vec<LanAddress>,
    pub device: Option<LanDevice>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanAddress {
    pub ip: String,
    pub name: String,
    pub url: String,
    pub qr_svg: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanDevice {
    pub name: String,
    pub connected_at: String,
    pub online: bool,
}

fn qr_svg(text: &str) -> String {
    QrCode::new(text.as_bytes())
        .map(|code| code.render::<svg::Color>().min_dimensions(220, 220).build())
        .unwrap_or_default()
}

fn address(candidate: net::Candidate, port: u16, token: &str) -> LanAddress {
    let origin = format!("http://{}:{port}", candidate.ip);
    LanAddress {
        ip: candidate.ip.to_string(),
        name: candidate.name,
        url: format!("{origin}/"),
        qr_svg: qr_svg(&format!("{origin}/pair#{token}")),
    }
}

pub(crate) fn snapshot(shared: &Shared) -> LanStatus {
    let auth = lock(&shared.auth);
    if let Some(id) = auth.pending_id() {
        return LanStatus {
            running: true,
            port: Some(shared.port),
            pending_pair_id: Some(id.to_owned()),
            ..LanStatus::default()
        };
    }
    let Some(session) = auth.session() else {
        let addresses = net::local_addresses()
            .into_iter()
            .map(|candidate| address(candidate, shared.port, auth.token()))
            .collect();
        return LanStatus {
            running: true,
            port: Some(shared.port),
            pairing_code: Some(auth.code().to_owned()),
            pending_pair_id: None,
            addresses,
            device: None,
        };
    };
    LanStatus {
        running: true,
        port: Some(shared.port),
        pairing_code: None,
        pending_pair_id: None,
        addresses: Vec::new(),
        device: Some(LanDevice {
            name: session.device.clone(),
            connected_at: session.connected_at.clone(),
            online: session.hub.online(),
        }),
    }
}
