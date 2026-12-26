#[expect(clippy::allow_attributes)]
mod proto {
    // The management_interface and relay_selector modules need to be siblings
    // to reflect the file structure of the protos.
    pub mod management_interface {
        tonic::include_proto!("mullvad_daemon.management_interface");
    }
    pub use management_interface::*;

    pub mod relay_selector {
        tonic::include_proto!("mullvad_daemon.relay_selector");
    }
}
pub use proto::*;

mod conversions;

macro_rules! redacted_debug {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl std::fmt::Debug for $ty {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    f.write_str(concat!(stringify!($ty), "(<redacted>)"))
                }
            }
        )+
    };
}

redacted_debug!(
    HomeImportRequest,
    home_import_request::Source,
    HomeImportConfiguration,
    HomeImportManual,
    HomeImportDraft,
    HomeImportRoutes,
    HomeConditions,
    HomeAmnezia,
    HomeConditionNetwork,
    HomeConditionPause,
    home_condition_pause::Reason,
);

pub use prost_types::{Duration, Timestamp};

pub use conversions::*;

// Re-export the relay selector service types
pub use proto::relay_selector::relay_selector_service_client;
pub use proto::relay_selector::relay_selector_service_server;

// Re-export the client and server types for convenience
pub type RelaySelectorServiceClient =
    relay_selector_service_client::RelaySelectorServiceClient<crate::Channel>;
pub use relay_selector_service_server::{RelaySelectorService, RelaySelectorServiceServer};
