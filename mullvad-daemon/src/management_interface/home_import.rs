use crate::settings::home_import::{
    self, ConfirmError, Draft, Fault, ImportError, Manual, Preview, Refusal,
};
use mullvad_management_interface::{Code, Status, types};
#[cfg(any(target_os = "android", target_os = "linux"))]
use uuid::Uuid;
use zeroize::Zeroizing;

/// Parse the input of a preview. Only a request without any input is an error of the caller; a
/// configuration that cannot be imported gives the reason to show.
pub(super) fn parse(request: types::HomeImportRequest) -> Result<Result<Draft, Refusal>, Status> {
    use types::home_import_request::Source;
    let source = request
        .source
        .ok_or_else(|| Status::invalid_argument("Missing Home import source"))?;
    let draft = match source {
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
    };
    Ok(draft.map_err(|error| Refusal::from(&error)))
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
            ConfirmError::Save(error) => {
                let details = error.not_saved_because().unwrap_or_default();
                let (code, message) = match Self::from(error).code() {
                    Code::Aborted => (Code::Aborted, "Local or Home policy changed; preview again"),
                    Code::InvalidArgument => (
                        Code::InvalidArgument,
                        "Home policy is invalid or collides with Local policy",
                    ),
                    _ => (Code::Internal, "Unable to save Home tunnel"),
                };
                Self::with_details(code, message, details.into())
            }
        }
    }
}

/// The answer to a preview that was refused.
pub(super) fn refused(refusal: Refusal) -> types::HomeImportResult {
    use types::home_import_refusal::{Fault as WireFault, Reason};
    let (reason, field) = match refusal {
        Refusal::Unrecognized => (Reason::Unrecognized, ""),
        Refusal::TooLarge => (Reason::TooLarge, ""),
        Refusal::Damaged => (Reason::Damaged, ""),
        Refusal::NewerFormat => (Reason::NewerFormat, ""),
        Refusal::Subscription => (Reason::Subscription, ""),
        Refusal::AdminLink => (Reason::AdminLink, ""),
        Refusal::OtherProtocol => (Reason::OtherProtocol, ""),
        Refusal::Ambiguous => (Reason::Ambiguous, ""),
        Refusal::Incomplete => (Reason::Incomplete, ""),
        Refusal::InvalidField(field, _) => (Reason::InvalidField, field),
    };
    let fault = match refusal {
        Refusal::InvalidField(_, Fault::Missing) => WireFault::Missing,
        Refusal::InvalidField(_, Fault::Twice) => WireFault::Twice,
        _ => WireFault::Wrong,
    };
    let refusal = types::HomeImportRefusal {
        reason: reason.into(),
        field: field.to_owned(),
        fault: fault.into(),
    };
    types::HomeImportResult {
        result: Some(types::home_import_result::Result::Refusal(refusal)),
    }
}

impl From<Preview> for types::HomeImportResult {
    fn from(preview: Preview) -> Self {
        Self {
            result: Some(types::home_import_result::Result::Draft(preview.into())),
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
            amnezia_wg: profile.amnezia.is_some(),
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
        let draft = parse(config)
            .expect("complete request")
            .expect("valid wire configuration");
        let preview = home_import::Imports::default()
            .preview(draft, &Default::default())
            .expect("preview for valid configuration");
        assert_eq!(preview.profile.endpoint_host, "example.test");
        let result = types::HomeImportResult::from(preview).result;
        assert!(matches!(
            result,
            Some(types::home_import_result::Result::Draft(draft))
                if draft.endpoint_host == "example.test"
        ));
    }

    #[test]
    fn the_preview_names_the_protocol_of_the_tunnel() {
        let private = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";
        let public = "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=";
        let preview = |parameters: &str| {
            let config = format!(
                "[Interface]\nPrivateKey = {private}\nAddress = 10.0.0.2/24\n{parameters}\
                 [Peer]\nPublicKey = {public}\nAllowedIPs = 192.0.2.0/24\nEndpoint = example.test:51820\n",
            );
            let draft = home_import::text(config.as_bytes()).expect("valid configuration");
            let preview = home_import::Imports::default()
                .preview(draft, &Default::default())
                .expect("preview for valid configuration");
            types::HomeImportPreview::from(preview)
        };
        assert!(!preview("").amnezia_wg);
        assert!(!preview("S1 = 0\n").amnezia_wg);
        assert!(preview("Jc = 4\nJmin = 40\nJmax = 70\n").amnezia_wg);
    }

    #[test]
    fn a_refusal_names_the_setting_and_only_a_missing_source_is_an_error() {
        use types::home_import_refusal::{Fault, Reason};
        let config = |text: &str| types::HomeImportRequest {
            source: Some(Source::Configuration(types::HomeImportConfiguration {
                utf8: text.as_bytes().to_vec(),
            })),
        };
        let manual = types::HomeImportRequest {
            source: Some(Source::Manual(types::HomeImportManual {
                private_key: "canary".to_owned(),
                ..Default::default()
            })),
        };
        let twice = "[Interface]\nMTU = 1420\nMTU = 1420\n";
        for (request, reason, field, fault) in [
            (config("canary"), Reason::Unrecognized, "", Fault::Wrong),
            (
                config(&" ".repeat(65537)),
                Reason::TooLarge,
                "",
                Fault::Wrong,
            ),
            (config(twice), Reason::InvalidField, "MTU", Fault::Twice),
            (
                config("[Interface]\n[Peer]\n"),
                Reason::InvalidField,
                "PrivateKey",
                Fault::Missing,
            ),
            (
                config("[Interface]\nPrivateKey = canary\n"),
                Reason::InvalidField,
                "PrivateKey",
                Fault::Wrong,
            ),
            (manual, Reason::InvalidField, "PrivateKey", Fault::Wrong),
        ] {
            let refusal = parse(request).expect("complete request").err().unwrap();
            let expected = types::HomeImportRefusal {
                reason: reason.into(),
                field: field.to_owned(),
                fault: fault.into(),
            };
            let result = refused(refusal);
            assert!(!format!("{refusal:?} {result:?}").contains("canary"));
            assert_eq!(
                result.result,
                Some(types::home_import_result::Result::Refusal(expected))
            );
        }
        let error = parse(types::HomeImportRequest { source: None })
            .err()
            .unwrap();
        assert_eq!(error.code(), Code::InvalidArgument);
    }

    /// `{"hostName":"canary","userName":"canary","password":"canary","port":22}`
    const ADMIN_LINK: &str = "vpn://eyJob3N0TmFtZSI6ImNhbmFyeSIsInVzZXJOYW1lIjoiY2FuYXJ5Ii\
        wicGFzc3dvcmQiOiJjYW5hcnkiLCJwb3J0IjoyMn0";
    /// `{"config_version":2,"auth_data":{"api_key":"canary"}}`
    const SUBSCRIPTION_LINK: &str =
        "vpn://eyJjb25maWdfdmVyc2lvbiI6MiwiYXV0aF9kYXRhIjp7ImFwaV9rZXkiOiJjYW5hcnkifX0";

    #[test]
    fn nothing_of_a_refused_link_reaches_the_answer() {
        for (link, refusal) in [
            (ADMIN_LINK, Refusal::AdminLink),
            (SUBSCRIPTION_LINK, Refusal::Subscription),
        ] {
            let request = types::HomeImportRequest {
                source: Some(Source::Configuration(types::HomeImportConfiguration {
                    utf8: link.as_bytes().to_vec(),
                })),
            };
            let secret = &link["vpn://".len()..];
            let shown = format!("{request:?}");
            let refused_with = parse(request).expect("complete request").err();
            assert_eq!(refused_with, Some(refusal));
            let answer = refused(refusal);
            let shown = format!("{shown} {refused_with:?} {answer:?}");
            assert!(!shown.contains("canary") && !shown.contains(secret));
            // Only the number of the reason is sent.
            let Some(types::home_import_result::Result::Refusal(wire)) = answer.result else {
                panic!("not a refusal");
            };
            assert_eq!(wire.field, "");
        }
    }

    #[test]
    fn every_reason_has_its_own_value_on_the_wire() {
        let refusals = [
            Refusal::Unrecognized,
            Refusal::TooLarge,
            Refusal::Damaged,
            Refusal::NewerFormat,
            Refusal::Subscription,
            Refusal::AdminLink,
            Refusal::OtherProtocol,
            Refusal::Ambiguous,
            Refusal::Incomplete,
            Refusal::InvalidField("MTU", Fault::Twice),
        ];
        for (value, refusal) in (0i32..).zip(refusals) {
            let Some(types::home_import_result::Result::Refusal(wire)) = refused(refusal).result
            else {
                panic!("not a refusal");
            };
            assert_eq!(wire.reason, value);
            assert_eq!(wire.field, if value == 9 { "MTU" } else { "" });
            assert_eq!(wire.fault, if value == 9 { 2 } else { 0 });
        }
    }
}
