use super::*;

fn source() -> (String, String, String) {
    let private = STANDARD.encode([1; 32]);
    let public = STANDARD.encode([2; 32]);
    let psk = STANDARD.encode([3; 32]);
    (private, public, psk)
}

const ADDRESSES: &str = "10.0.0.2/24, fd00::2/64";
const ALLOWED: &str = "0.0.0.0/0, ::/0, 192.168.1.88/24, fd01::2/64";
const ENDPOINT: &str = "[2001:db8::1]:51820";
const DNS: &str = "10.0.0.1, HOME.Example., fd00::1";
const HOOK: &str = "inert hook canary, must not appear in the preview";

fn config() -> String {
    let (private, public, psk) = source();
    format!(
        "[Interface]\nPrivateKey = {private}\nAddress = {ADDRESSES}\nDNS = {DNS}\nMTU = 1420\nPostUp = {HOOK}\n\
             [Peer]\nPublicKey = {public}\nPresharedKey = {psk}\nAllowedIPs = {ALLOWED}\nEndpoint = {ENDPOINT}\nPersistentKeepalive = 25\n"
    )
}

#[test]
fn paste_file_and_manual_share_normalization_and_only_report_hook_names() {
    let (private, public, psk) = source();
    let wire = config();
    let pasted = text(wire.as_bytes()).unwrap();
    let file = text(format!("\u{feff}{}", wire.replace('\n', "\r\n")).as_bytes()).unwrap();
    let manual = manual(Manual {
        private_key: &private,
        public_key: &public,
        preshared_key: &psk,
        addresses: ADDRESSES,
        dns: DNS,
        mtu: "1420",
        allowed_ips: ALLOWED,
        endpoint: ENDPOINT,
        keepalive: "25",
    })
    .unwrap();
    assert_eq!(pasted.profile, file.profile);
    assert_eq!(pasted.profile, manual.profile);
    assert_eq!(pasted.credentials.as_bytes(), manual.credentials.as_bytes());
    assert_eq!(pasted.dns_search, manual.dns_search);
    assert_eq!(pasted.dns_search, ["home.example"]);
    assert_eq!(pasted.profile.dns_servers.len(), 2);
    assert_eq!(pasted.profile.addresses[0].ip().to_string(), "10.0.0.2");
    assert_eq!(pasted.profile.endpoint_host, "2001:db8::1");
    assert_eq!(pasted.profile.peer_allowed_ips.len(), 4);
    assert_eq!(
        pasted.profile.routed_prefixes,
        [
            "192.168.1.0/24".parse().unwrap(),
            "fd01::/64".parse().unwrap()
        ]
    );
    assert_eq!(pasted.ignored[0].section.name(), "Interface");
    assert_eq!(pasted.ignored[0].key, "PostUp");
    assert_eq!(pasted.ignored[0].line, 6);
    assert_eq!(pasted.dns_search, ["home.example"]);
    let projected =
        serde_json::to_string(&pasted.profile).unwrap() + &format!("{:?}", pasted.ignored);
    for canary in [private.as_str(), psk.as_str(), HOOK] {
        assert!(!projected.contains(canary));
    }
}

#[test]
fn malformed_input_errors_are_scoped_without_values() {
    assert_eq!(text(&[0xff]).err(), Some(ImportError::Encoding));
    assert_eq!(
        text(&vec![b' '; MAX_INPUT_BYTES + 1]).err(),
        Some(ImportError::TooLarge)
    );
    for input in [
        config() + "[Peer]\n",
        config() + "[Interface]\n",
        config() + "garbage\n",
    ] {
        assert!(matches!(
            text(input.as_bytes()),
            Err(ImportError::Structure(_))
        ));
    }
    let (private, _, _) = source();
    let invalid = config().replace(&private, "malformed-private-canary");
    let error = text(invalid.as_bytes()).err().unwrap();
    assert_eq!(
        error,
        ImportError::Field {
            field: "PrivateKey",
            line: 2
        }
    );
    assert!(!error.to_string().contains("malformed-private-canary"));
    assert!(matches!(
        text((config() + "PersistentKeepalive = 25").as_bytes()),
        Err(ImportError::Duplicate { .. })
    ));
    for input in ["2001:db8::1:51820", "bad host:51820", "home.example:0"] {
        assert!(matches!(
            text(config().replace(ENDPOINT, input).as_bytes()),
            Err(ImportError::Field {
                field: "Endpoint",
                ..
            })
        ));
    }
}

#[test]
fn edited_routes_are_canonical_unique_and_never_default() {
    let routes = |routes: &[&str]| {
        edited_routes(&routes.iter().map(ToString::to_string).collect::<Vec<_>>())
    };
    assert_eq!(
        routes(&[" 192.168.1.4/28", "192.168.1.0/28", "fd01::2"]),
        Ok(vec![
            "192.168.1.0/28".parse().unwrap(),
            "fd01::2/128".parse().unwrap()
        ])
    );
    assert_eq!(routes(&[]), Ok(vec![]));
    for refused in ["0.0.0.0/0", "::/0", "", "home.example"] {
        assert_eq!(routes(&[refused]), Err(ImportError::Route), "{refused}");
    }
    assert_eq!(
        routes(&[&" ".repeat(MAX_INPUT_BYTES + 1)]),
        Err(ImportError::TooLarge)
    );
}
