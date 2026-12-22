/// Lyra device type advertised by the Linux runtime.
///
/// Type 14 is the macOS-compatible identity used by the Linux port. Phones
/// choose the share-sheet icon from this type but the label from the
/// `market_name` property, so keeping type 14 preserves the "Linux" label.
/// Type 4 gives a generic computer icon, but phones then label the device as
/// a Xiaomi laptop instead of using the market name.
pub const LYRA_DEVICE_TYPE: u64 = 14;

/// Label shown on Xiaomi phones for this PC in the share sheet.
pub const LYRA_DEVICE_LABEL: &str = "Linux";

pub mod account;
pub mod advertisement;
pub mod clipboard;
pub(crate) mod clipboard_files;
pub mod file_channel;
pub mod file_offer;
pub mod file_protocol;
pub mod file_store;
pub mod file_stream;
pub mod file_transport;
pub mod handshake;
pub mod http;
pub mod mdns;
pub mod message_center;
pub mod networking;
pub mod private;
pub mod scrcpy;
pub mod share_queue;
pub mod share_sender;
pub mod transport;
pub mod wire;
