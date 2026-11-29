//! Authenticated device capabilities shared by HyperConnect services.
use crate::wire::{self, Field, message};
use serde::Deserialize;

pub const DEVICE_NAME: &str = "HyperConnect Linux";
pub const FILE_DISCOVERY: &str = "miLyraShare";
pub const FILE_TRANSFER: &str = "miLyraShareTransfer";
pub const PC_PACKAGE: &str = "com.xiaomi.hyperConnect";
pub const PHONE_PACKAGE: &str = "com.miui.mishare.connectivity";

pub fn local_device_name() -> String {
    if let Ok(name) = std::fs::read_to_string("/etc/hostname") {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return trimmed.chars().take(48).collect();
        }
    }
    "Linux PC".to_owned()
}

#[derive(Clone, Debug, Deserialize)]
pub struct Service {
    pub name: String,
    pub package: String,
    #[serde(default)]
    pub data: Vec<u8>,
}

impl Service {
    pub(crate) fn local_services() -> Vec<Self> {
        vec![Self::clipboard(), Self::file_discovery(), Self::file_transfer()]
    }
    pub fn clipboard() -> Self {
        Self {
            name: "universalClipboard".into(),
            package: "com.milink.service".into(),
            data: vec![0],
        }
    }
    pub fn file_discovery() -> Self {
        Self {
            name: FILE_DISCOVERY.into(),
            package: PC_PACKAGE.into(),
            data: vec![0, 0, 0, 0, 0, 0, 0, 1],
        }
    }
    pub fn file_transfer() -> Self {
        Self {
            name: FILE_TRANSFER.into(),
            package: PC_PACKAGE.into(),
            data: vec![],
        }
    }
    pub(crate) fn encode(&self) -> anyhow::Result<Vec<u8>> {
        anyhow::ensure!(
            valid_identifier(&self.name)
                && valid_identifier(&self.package)
                && self.data.len() <= 1024,
            "Invalid service advertisement"
        );
        let mut out = message(1, self.name.as_bytes());
        out.extend(message(2, self.package.as_bytes()));
        if !self.data.is_empty() {
            out.extend(message(3, &self.data));
        }
        Ok(out)
    }
    fn decode(bytes: &[u8]) -> Option<Self> {
        let name = std::str::from_utf8(wire::bytes_field(bytes, 1)?).ok()?;
        let package = std::str::from_utf8(wire::bytes_field(bytes, 2)?).ok()?;
        let data = wire::bytes_field(bytes, 3).unwrap_or_default();
        if !valid_identifier(name) || !valid_identifier(package) || data.len() > 1024 {
            return None;
        }
        Some(Self {
            name: name.into(),
            package: package.into(),
            data: data.into(),
        })
    }
}

fn valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

#[derive(Clone, Debug)]
pub struct Peer {
    pub name: String,
    pub id: String,
    pub device_type: u64,
    pub services: Vec<Service>,
}

impl Peer {
    pub fn can_share_files(&self) -> bool {
        self.services
            .iter()
            .any(|s| s.name == FILE_DISCOVERY && (s.package == PHONE_PACKAGE || s.package == PC_PACKAGE))
            && self
                .services
                .iter()
                .any(|s| s.name == FILE_TRANSFER && (s.package == PHONE_PACKAGE || s.package == PC_PACKAGE))
    }
}

pub fn peer(payload: &[u8]) -> Option<Peer> {
    if payload.first() != Some(&0) {
        return None;
    }
    let packet = &payload[1..];
    let command = wire::fields(packet)?.into_iter().find_map(|f| match f {
        Field::Integer(1, n) => Some(n),
        _ => None,
    })?;
    let device = match command {
        1 => wire::bytes_field(wire::bytes_field(packet, 5)?, 2)?,
        2 => wire::bytes_field(wire::bytes_field(packet, 6)?, 3)?,
        _ => return None,
    };
    let name = std::str::from_utf8(wire::bytes_field(device, 1)?).ok()?;
    let id = std::str::from_utf8(wire::bytes_field(device, 3)?).ok()?;
    if name.len() > 256
        || name.chars().any(char::is_control)
        || !(8..=128).contains(&id.len())
        || id.len() % 2 != 0
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let mut device_type = None;
    let mut services = Vec::new();
    for field in wire::fields(device)? {
        match field {
            Field::Integer(2, n) => device_type = Some(n),
            Field::Bytes(14, value) => {
                if services.len() == 128 {
                    return None;
                }
                services.push(Service::decode(value)?);
            }
            _ => (),
        }
    }
    Some(Peer {
        name: name.into(),
        id: id.into(),
        device_type: device_type?,
        services,
    })
}
