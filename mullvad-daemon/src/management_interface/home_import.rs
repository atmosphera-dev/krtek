use crate::settings::home_import::{self, ConfirmError, Draft, ImportError, Manual, Preview};
use mullvad_management_interface::{Code, Status, types};
#[cfg(any(target_os = "android", target_os = "linux"))]
use uuid::Uuid;
use zeroize::Zeroizing;

pub(super) fn parse(request: types::HomeImportRequest) -> Result<Draft, Status> {
    use types::home_import_request::Source;
    let source = request
        .source
        .ok_or_else(|| Status::invalid_argument("Missing Home import source"))?;
    match source {
        Source::Configuration(config) => home_import::text(&Zeroizing::new(config.utf8)),
        Source::Manual(form) => {
            let private_key = Zeroizing::new(form.private_key);
            let preshared_key = Zeroizing::new(form.preshared_key);
            home_import::manual(Manual {
                private_key: &private_key,
                addresses: &form.addresses,
                dns: &form.dns,
                mtu: &form.mtu,
                public_key: &form.public_key,
                preshared_key: &preshared_key,
                allowed_ips: &form.allowed_ips,
                endpoint: &form.endpoint,
                keepalive: &form.keepalive,
            })
        }
    }
    .map_err(|error| ImportError::from(error).into())
}

#[cfg(any(target_os = "android", target_os = "linux"))]
pub(super) fn draft_id(draft: Option<types::HomeImportDraft>) -> Result<Uuid, Status> {
    draft
        .and_then(|draft| Uuid::parse_str(&draft.id).ok())
        .ok_or_else(|| Status::invalid_argument("Invalid Home draft identifier"))
}

impl From<ImportError> for Status {
    fn from(error: ImportError) -> Self {
        let message = error.to_string();
        match error {
            ImportError::NoDraft => Self::failed_precondition(message),
            _ => Self::invalid_argument(message),
        }
    }
}

impl From<ConfirmError> for Status {
    fn from(error: ConfirmError) -> Self {
        match error {
            ConfirmError::Import(error) => error.into(),
            ConfirmError::Save(error) => match Self::from(error).code() {
                Code::Aborted => Self::aborted("Local or Home policy changed; preview again"),
                Code::InvalidArgument => {
                    Self::invalid_argument("Home policy is invalid or collides with Local policy")
                }
                Code::Unimplemented => Self::unimplemented("Not available on this system yet"),
                _ => Self::internal("Unable to save Home tunnel"),
            },
        }
    }
}

impl From<Preview> for types::HomeImportPreview {
    fn from(preview: Preview) -> Self {
        let profile = preview.profile;
        Self {
            draft: Some(types::HomeImportDraft {
                id: preview.id.to_string(),
            }),
            routed_prefixes: profile
                .routed_prefixes
                .iter()
                .map(ToString::to_string)
                .collect(),
            peer_allowed_ips: profile
                .peer_allowed_ips
                .iter()
                .map(ToString::to_string)
                .collect(),
            addresses: profile.addresses.iter().map(ToString::to_string).collect(),
            endpoint_host: profile.endpoint_host,
            endpoint_port: u32::from(profile.endpoint_port),
            persistent_keepalive: profile.persistent_keepalive.map(u32::from),
            mtu: profile.mtu.map(u32::from),
            dns_servers: profile
                .dns_servers
                .iter()
                .map(ToString::to_string)
                .collect(),
            dns_search: preview.dns_search,
            ignored: preview
                .ignored
                .into_iter()
                .map(|item| types::home_import_preview::IgnoredDirective {
                    section: item.section.name().to_owned(),
                    key: item.key,
                    line: u32::try_from(item.line).expect("line count bounded by input bytes"),
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use types::home_import_request::Source;

    #[test]
    fn home_import_wire_configuration_is_redacted_and_reaches_parser() {
        let private = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";
        let public = "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=";
        let request = |utf8| types::HomeImportRequest {
            source: Some(Source::Configuration(types::HomeImportConfiguration {
                utf8,
            })),
        };
        let config = request(
            format!(
                "[Interface]\nPrivateKey = {private}\nAddress = 10.0.0.2/24\n\
                 [Peer]\nPublicKey = {public}\nAllowedIPs = 192.0.2.0/24\nEndpoint = example.test:51820\n"
            )
            .into_bytes(),
        );
        let empty = request(Vec::new());
        let Some(Source::Configuration(body)) = &config.source else {
            panic!("missing configuration source");
        };
        let Some(Source::Configuration(empty_body)) = &empty.source else {
            panic!("missing empty configuration source");
        };
        for (actual, redacted) in [
            (format!("{config:?}"), format!("{empty:?}")),
            (
                format!("{:?}", config.source),
                format!("{:?}", empty.source),
            ),
            (format!("{body:?}"), format!("{empty_body:?}")),
        ] {
            assert!(
                !actual.contains(private) && actual == redacted,
                "Home import Debug exposed configuration"
            );
        }
        let draft = parse(config).expect("valid wire configuration");
        let preview = home_import::Imports::default()
            .preview(draft, &Default::default())
            .expect("preview for valid configuration");
        assert_eq!(preview.profile.endpoint_host, "example.test");
    }
}
