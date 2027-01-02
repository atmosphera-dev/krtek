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

const PARAMETERS: &str = "Jc = 4\nJmin = 10\nJmax = 50\nS1 = 15\nS2 = 33\nS3 = 47\nS4 = 60\n\
    H1 = 100000-199999\nH2 = 200000\nH3 = 300000\nH4 = 400000\nI1 = <r 2><b 0x4711>\n\
    RekeyTimeout = 3-7\nRandomTrailers = on\n";

/// The usual configuration with more lines at the end of its interface section.
fn with_interface_lines(lines: &str) -> String {
    config().replacen("[Peer]", &format!("{lines}[Peer]"), 1)
}

fn imported(config: &str) -> Draft {
    text(config.as_bytes()).unwrap_or_else(|error| panic!("{error}"))
}

fn refusal(config: &str) -> ImportError {
    text(config.as_bytes()).err().expect("accepted")
}

#[test]
fn amnezia_settings_and_the_header_key_are_stored_apart() {
    let key = STANDARD.encode([4; 32]);
    let lines = format!("{PARAMETERS}HeaderProtectionKey = {key}\n");
    for (lines, header_protection, flags) in [(lines.as_str(), true, 3), (PARAMETERS, false, 1)] {
        let draft = imported(&with_interface_lines(lines));
        let amnezia = draft.profile.amnezia.as_ref().unwrap();
        assert_eq!(amnezia.parameters, PARAMETERS);
        assert_eq!(amnezia.header_protection, header_protection);
        assert_eq!(draft.credentials.as_bytes().len(), 97);
        assert_eq!(draft.credentials.as_bytes()[0], flags);
        let (config, header_key) = draft.credentials.amnezia(Some(amnezia)).unwrap().unwrap();
        assert_eq!(config.to_text(), PARAMETERS);
        assert_eq!(
            header_key.map(|key| *key.as_bytes()),
            header_protection.then_some([4; 32])
        );
        // Only the hook of the usual configuration is unsupported.
        assert_eq!(draft.ignored.len(), 1);
        let shown = format!("{:?} {:?}", draft.profile, draft.ignored)
            + &serde_json::to_string(&draft.profile).unwrap();
        assert!(!shown.contains(&key));
    }
}

#[test]
fn defaults_without_a_header_key_stay_plain_wireguard() {
    let plain = imported(&config());
    assert_eq!(plain.profile.amnezia, None);
    let zero_key = format!("HeaderProtectionKey = {}\n", STANDARD.encode([0; 32]));
    for lines in [
        "Jc = 0\nS1 = 0\nH1 = 1\nH2 = 2\nH3 = 3\nH4 = 4\nRandomTrailers = off\n",
        "Jc =\nH1 = \nI1 =\nHeaderProtectionKey =\n",
        "ContentPaddingAddition = 10-100\nDisableCookies = on\nRekeyTimeout = 0\n",
        &zero_key,
    ] {
        let draft = imported(&with_interface_lines(lines));
        assert_eq!(draft.profile, plain.profile);
        assert_eq!(draft.credentials.as_bytes(), plain.credentials.as_bytes());
        assert_eq!(draft.ignored.len(), 1);
    }
}

#[test]
fn amnezia_errors_name_the_key_and_never_its_value() {
    let field = |field, line| ImportError::Field { field, line };
    let too_large = ConfigError::TooLarge("Jc");
    let padding = ConfigError::MissingNoncePadding("S1");
    let key = STANDARD.encode([4; 32]);
    for (lines, error) in [
        ("Jc = 4711x\n", field("Jc", 7)),
        ("H1 = 4711-471\n", field("H1", 7)),
        ("I1 = <x 4711>\n", field("I1", 7)),
        ("Jc = $JUNK_4711\n", field("Jc", 7)),
        (
            "ContentPaddingAddition = 4711x\n",
            field("ContentPaddingAddition", 7),
        ),
        ("DisableCookies = 4711x\n", field("DisableCookies", 7)),
        (
            "HeaderProtectionKey = 4711\n",
            field("HeaderProtectionKey", 7),
        ),
        (
            "S1 = 4711\ns1 = 4711\n",
            ImportError::Duplicate {
                field: "S1",
                line: 8,
            },
        ),
        ("Jc = 4711\n", ImportError::Amnezia(too_large)),
        (
            &format!("HeaderProtectionKey = {key}\n"),
            ImportError::Amnezia(padding),
        ),
    ] {
        let refused = refusal(&with_interface_lines(lines));
        assert_eq!(refused, error);
        let shown = format!("{refused} {refused:?}");
        assert!(!shown.contains("471") && !shown.contains(&key), "{shown}");
    }
    // Ignoring them would import plain WireGuard for a server that does not speak it.
    assert_eq!(refusal(&(config() + "S1 = 15\n")), field("S1", 13));
    let misplaced = refusal(&(config() + &format!("HeaderProtectionKey = {key}\n")));
    assert_eq!(misplaced, field("HeaderProtectionKey", 13));
    let ignored = imported(&(config() + "AdvancedSecurity = on\n")).ignored;
    assert_eq!(ignored[1].key, "AdvancedSecurity");
}

#[test]
fn keepalive_takes_the_lower_end_of_a_range_unless_it_is_zero() {
    for (value, expected) in [
        ("25", Some(25)),
        ("+25", Some(25)),
        ("25-35", Some(25)),
        ("0-35", Some(35)),
        ("0", None),
        ("0-0", None),
        ("off", None),
        ("(off)", None),
        ("", None),
    ] {
        let line = format!("PersistentKeepalive = {value}\n");
        let draft = imported(&config().replace("PersistentKeepalive = 25\n", &line));
        assert_eq!(draft.profile.persistent_keepalive, expected, "{value}");
    }
    for value in ["35-25", "25-65536", "65536", "often", "25,35"] {
        let line = format!("PersistentKeepalive = {value}\n");
        assert!(matches!(
            refusal(&config().replace("PersistentKeepalive = 25\n", &line)),
            ImportError::Field {
                field: "PersistentKeepalive",
                ..
            }
        ));
    }
}

#[test]
fn only_the_two_dns_placeholders_are_dropped() {
    let with_dns = |dns: &str| config().replace(DNS, dns);
    let draft = imported(&with_dns("$PRIMARY_DNS, $SECONDARY_DNS"));
    assert!(draft.profile.dns_servers.is_empty() && draft.dns_search.is_empty());
    let draft = imported(&with_dns("$PRIMARY_DNS, 10.0.0.1"));
    assert_eq!(
        draft.profile.dns_servers,
        ["10.0.0.1".parse::<IpAddr>().unwrap()]
    );
    for dns in ["$OTHER_DNS", "10.0.0.1, $PRIMARY", "$primary_dns"] {
        assert_eq!(
            refusal(&with_dns(dns)),
            ImportError::Field {
                field: "DNS",
                line: 4
            }
        );
    }
    let endpoint = config().replace(ENDPOINT, "$SERVER_IP_ADDRESS:51820");
    assert!(matches!(
        refusal(&endpoint),
        ImportError::Field {
            field: "Endpoint",
            ..
        }
    ));
}

#[test]
fn empty_values_and_list_entries_count_as_missing() {
    let (_, _, psk) = source();
    let without = config()
        .replace(&format!("PresharedKey = {psk}\n"), "")
        .replace(&format!("DNS = {DNS}\n"), "")
        .replace("MTU = 1420\n", "");
    let empty = config()
        .replace(&psk, "")
        .replace(DNS, " , ")
        .replace("MTU = 1420", "MTU =")
        .replace(ALLOWED, &format!("{ALLOWED},"));
    let (without, empty) = (imported(&without), imported(&empty));
    assert_eq!(without.profile, empty.profile);
    assert_eq!(without.credentials.as_bytes(), empty.credentials.as_bytes());
    for (value, field) in [
        (ADDRESSES, "Address"),
        (ALLOWED, "AllowedIPs"),
        (ENDPOINT, "Endpoint"),
    ] {
        assert_eq!(
            refusal(&config().replace(value, "")),
            ImportError::Missing(field)
        );
    }
}

#[test]
fn every_error_becomes_a_reason_that_names_at_most_the_setting() {
    let (private, _, _) = source();
    for (input, reason) in [
        (" ".repeat(MAX_INPUT_BYTES + 1), Refusal::TooLarge),
        (String::new(), Refusal::Unrecognized),
        ("hello".to_owned(), Refusal::Unrecognized),
        (config() + "[Peer]\n", Refusal::Unrecognized),
        (
            config().replace(&private, "canary"),
            Refusal::InvalidField("PrivateKey", Fault::Wrong),
        ),
        (
            config().replace(ENDPOINT, ""),
            Refusal::InvalidField("Endpoint", Fault::Missing),
        ),
        (
            with_interface_lines("MTU = 1420\n"),
            Refusal::InvalidField("MTU", Fault::Twice),
        ),
        (
            config() + "PersistentKeepalive = 25\n",
            Refusal::InvalidField("PersistentKeepalive", Fault::Twice),
        ),
        (
            with_interface_lines("Jc = 4711\n"),
            Refusal::InvalidField("Jc", Fault::Wrong),
        ),
        (
            with_interface_lines("H1 = 5-9\nH3 = 7\n"),
            Refusal::InvalidField("H1", Fault::Wrong),
        ),
    ] {
        assert_eq!(Refusal::from(&refusal(&input)), reason);
    }
    assert_eq!(Refusal::from(&ImportError::Encoding), Refusal::Unrecognized);
}
