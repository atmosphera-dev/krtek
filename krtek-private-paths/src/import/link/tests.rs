use super::{super::Fault, *};
use crate::import::{Draft, ImportError, MAX_INPUT_BYTES, text};
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use flate2::{Compression, write::ZlibEncoder};
use proptest::prelude::*;
use serde_json::{Value, json};
use std::io::Write;

const I1: &str = "<r 2><b 0x858000010001000000000669636c6f756403636f6d0000010001>";
const HEADER_KEY: &str = "BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQ=";
const PLACEHOLDERS: &str = "$PRIMARY_DNS, $SECONDARY_DNS";

/// Configurations in the form of Amnezia's templates, with throwaway keys.
fn versions() -> [(&'static str, &'static str, String); 3] {
    let config = |parameters: &str, keepalive: &str| {
        format!(
            "[Interface]\nAddress = 10.8.1.2/32\nDNS = {PLACEHOLDERS}\n\
             PrivateKey = AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=\n{parameters}\n\
             [Peer]\nPublicKey = AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=\n\
             PresharedKey = AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM=\n\
             AllowedIPs = 0.0.0.0/0, ::/0\nEndpoint = 192.0.2.10:55424\n\
             PersistentKeepalive = {keepalive}\n"
        )
    };
    [
        (
            "1.0",
            "amnezia-awg",
            config(
                "Jc = 4\nJmin = 10\nJmax = 50\nS1 = 86\nS2 = 118\nH1 = 1148596731\n\
                 H2 = 4001234567\nH3 = 91234567\nH4 = 2987654321\nI1 =\nI2 =\n",
                "25",
            ),
        ),
        (
            "2.0",
            "amnezia-awg2",
            config(
                &format!(
                    "Jc = 4\nJmin = 10\nJmax = 50\nS1 = 86\nS2 = 118\nS3 = 32\nS4 = 16\n\
                     H1 = 100000-199999\nH2 = 200000-299999\nH3 = 300000-399999\n\
                     H4 = 400000-499999\nI1 = {I1}\nHeaderProtectionKey =\nRekeyTimeout =\n"
                ),
                "",
            ),
        ),
        (
            "3.1",
            "amnezia-awg2",
            config(
                &format!(
                    "Jc = 5\nJmin = 10\nJmax = 50\nS1 = 12\nS2 = 12\nS3 = 12\nS4 = 12\n\
                     H1 = 1\nH2 = 2\nH3 = 3\nH4 = 4\nI1 = {I1}\n\
                     HeaderProtectionKey = {HEADER_KEY}\nContentPaddingAddition = 10-100\n\
                     RekeyAfterTime = 100-120\nRekeyTimeout = 3-7\nRandomTrailers = on\n"
                ),
                "25-35",
            ),
        ),
    ]
}

fn container(name: &str, protocol: &str, config: &str) -> Value {
    let last_config = json!({
        "config": config,
        "hostName": "192.0.2.10",
        "port": 55424,
        "client_priv_key": "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=",
        "mtu": "1376",
    });
    json!({
        "container": name,
        protocol: {
            "port": "55424",
            "transport_proto": "udp",
            "H1": "1148596731",
            "last_config": last_config.to_string(),
        },
    })
}

/// A connection as Amnezia shares it.
fn connection_json(name: &str, config: &str) -> Value {
    json!({
        "format_version": 1,
        "hostName": "192.0.2.10",
        "description": "Server 1",
        "defaultContainer": name,
        "dns1": "1.1.1.1",
        "dns2": "1.0.0.1",
        "containers": [container(name, "awg", config)],
    })
}

/// The usual connection, changed.
fn changed(change: impl FnOnce(&mut Value)) -> Value {
    let (_, name, config) = &versions()[0];
    let mut value = connection_json(name, config);
    change(&mut value);
    value
}

/// Qt's `qCompress`: the size as 32 bits, big endian, then a zlib stream.
fn qt_compress(text: &[u8]) -> Vec<u8> {
    let size = u32::try_from(text.len()).unwrap().to_be_bytes().to_vec();
    let mut encoder = ZlibEncoder::new(size, Compression::new(8));
    encoder.write_all(text).unwrap();
    encoder.finish().unwrap()
}

fn encoded(payload: &[u8]) -> String {
    format!("vpn://{}", URL_SAFE_NO_PAD.encode(payload))
}

/// Amnezia's export: `QJsonDocument::toJson` is indented and sorts the names.
fn exported(value: &Value) -> String {
    let text = serde_json::to_string_pretty(value).unwrap();
    encoded(&qt_compress(text.as_bytes()))
}

fn refusal(input: &str) -> Refusal {
    match text(input.as_bytes()) {
        Err(error) => Refusal::from(&error),
        Ok(_) => panic!("accepted"),
    }
}

fn imported(input: &str) -> Draft {
    text(input.as_bytes()).unwrap_or_else(|error| panic!("{error}"))
}

fn assert_same(link: &Draft, config: &Draft) {
    assert_eq!(link.profile, config.profile);
    assert_eq!(link.credentials.as_bytes(), config.credentials.as_bytes());
    assert_eq!(link.dns_search, config.dns_search);
    assert_eq!(link.ignored, config.ignored);
}

#[test]
fn links_of_every_version_give_the_tunnel_of_their_configuration() {
    for (version, name, config) in versions() {
        let expected = imported(&as_file(&config));
        assert!(expected.profile.amnezia.is_some(), "{version}");
        let value = connection_json(name, &config);
        let link = exported(&value);
        let bare = link.strip_prefix("vpn://").unwrap();
        for input in [
            link.clone(),
            encoded(value.to_string().as_bytes()),
            format!("\u{feff} \r\n{}\n", link.replacen("vpn", "VPN", 1)),
            format!("vpn://{}\n {}==", &bare[..60], &bare[60..]),
            bare.to_owned(),
        ] {
            // Padding is only right for some lengths, and Amnezia ignores it as well.
            let input = input.replace("==", padding(bare));
            assert_same(&imported(&input), &expected);
        }
    }
}

fn padding(encoded: &str) -> &'static str {
    ["", "", "==", "="][encoded.len() % 4]
}

#[test]
fn dns_and_mtu_of_a_link_only_fill_gaps() {
    let (_, name, config) = &versions()[0];
    let draft = |config: &str, dns1: Value| {
        let mut value = connection_json(name, config);
        value["dns1"] = dns1;
        imported(&exported(&value)).profile
    };
    let profile = draft(config, json!("not an address"));
    assert_eq!(
        profile.dns_servers,
        ["1.0.0.1".parse::<std::net::IpAddr>().unwrap()]
    );
    assert_eq!(profile.mtu, Some(1376));
    let own = config.replace(PLACEHOLDERS, "10.0.0.1\nMTU = 1280");
    let profile = draft(&own, json!(["1.1.1.1"]));
    assert_eq!(
        profile.dns_servers,
        ["10.0.0.1".parse::<std::net::IpAddr>().unwrap()]
    );
    assert_eq!(profile.mtu, Some(1280));

    let with_mtu = |mtu: &str| {
        let last_config = json!({"config": config, "mtu": mtu}).to_string();
        exported(&changed(|value| {
            value["containers"][0]["awg"]["last_config"] = json!(last_config);
        }))
    };
    assert_eq!(imported(&with_mtu("")).profile.mtu, None);
    assert_eq!(
        refusal(&with_mtu("20")),
        Refusal::InvalidField("MTU", Fault::Wrong)
    );
}

#[test]
fn each_kind_of_link_has_its_reason() {
    let (_, _, config) = &versions()[0];
    let set = |name: &'static str, content: Value| changed(|value| value[name] = content);
    let awg = |config: &str| container("amnezia-awg", "awg", config);
    let awg2 = |config: &str| container("amnezia-awg2", "awg", config);
    let xray = || container("amnezia-xray", "xray", "{}");
    let server_only = json!({"container": "amnezia-awg", "awg": {"port": "55424"}});
    let several = |containers: Vec<Value>, preferred: &'static str| {
        changed(|value| {
            value["containers"] = json!(containers);
            value["defaultContainer"] = json!(preferred);
        })
    };
    let many = (0..=MAX_CONTAINERS).map(|i| json!({"container": format!("c{i}")}));
    for (value, reason) in [
        (set("format_version", json!(2)), Refusal::NewerFormat),
        (set("format_version", json!("next")), Refusal::NewerFormat),
        (set("config_version", json!(1)), Refusal::Subscription),
        (set("api_config", json!({})), Refusal::Subscription),
        (set("auth_data", json!({})), Refusal::Subscription),
        (set("api_key", json!("")), Refusal::Subscription),
        (set("userName", json!("root")), Refusal::AdminLink),
        (set("password", json!("")), Refusal::AdminLink),
        (set("port", json!(22)), Refusal::AdminLink),
        (
            several(vec![xray()], "amnezia-xray"),
            Refusal::OtherProtocol,
        ),
        (set("containers", json!([])), Refusal::Incomplete),
        (json!({}), Refusal::Incomplete),
        (several(vec![server_only.clone()], ""), Refusal::Incomplete),
        (several(vec![awg("")], ""), Refusal::Incomplete),
        (
            several(
                vec![awg(&config.replace("192.0.2.10", "$SERVER_IP_ADDRESS"))],
                "",
            ),
            Refusal::Incomplete,
        ),
        (
            several(vec![awg(config), awg2(config)], "amnezia-xray"),
            Refusal::Ambiguous,
        ),
        (several(many.collect(), ""), Refusal::TooLarge),
        (
            several(vec![awg(&config.replace("Jc = 4", "Jc = 4711"))], ""),
            Refusal::InvalidField("Jc", Fault::Wrong),
        ),
        (several(vec![awg("hello")], ""), Refusal::Unrecognized),
        (
            several(vec![awg(&exported(&json!({})))], ""),
            Refusal::Damaged,
        ),
        (
            several(vec![awg(config), awg(config)], "amnezia-awg"),
            Refusal::Damaged,
        ),
    ] {
        assert_eq!(refusal(&exported(&value)), reason);
        assert_eq!(refusal(&encoded(value.to_string().as_bytes())), reason);
    }

    // Which one is meant is clear in these.
    let other = config.replace("192.0.2.10", "192.0.2.20");
    for containers in [
        several(vec![awg(&other), awg2(config)], "amnezia-awg2"),
        several(vec![awg2(config), awg(&other)], "amnezia-awg2"),
        several(vec![xray(), awg(config)], "amnezia-xray"),
        several(vec![server_only.clone(), awg2(config)], "amnezia-awg"),
    ] {
        let profile = imported(&exported(&containers)).profile;
        assert_eq!(profile.endpoint_host, "192.0.2.10");
    }
    // Older links have no version.
    let old = changed(|value| {
        value.as_object_mut().unwrap().remove("format_version");
        value["config_version"] = json!(0);
    });
    imported(&exported(&old));
}

#[test]
fn the_first_reason_that_applies_is_given() {
    let mut value = changed(|value| {
        value["format_version"] = json!(2);
        value["api_key"] = json!("key");
        value["userName"] = json!("root");
        value["containers"] = json!([]);
    });
    for (field, reason) in [
        ("format_version", Refusal::NewerFormat),
        ("api_key", Refusal::Subscription),
        ("userName", Refusal::AdminLink),
        ("containers", Refusal::Incomplete),
    ] {
        assert_eq!(refusal(&exported(&value)), reason);
        value.as_object_mut().unwrap().remove(field);
    }
}

/// Amnezia's template for plain WireGuard, with throwaway keys.
const WIREGUARD: &str = "[Interface]\nAddress = 10.8.0.2/32\nDNS = $PRIMARY_DNS, $SECONDARY_DNS\n\
    PrivateKey = AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=\n\n\
    [Peer]\nPublicKey = AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=\n\
    PresharedKey = AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM=\n\
    AllowedIPs = 0.0.0.0/0, ::/0\nEndpoint = 192.0.2.30:51820\nPersistentKeepalive = 25\n";

fn wireguard(config: &str) -> Value {
    container("amnezia-wireguard", "wireguard", config)
}

/// The usual link, with other containers.
fn with_containers(containers: Vec<Value>, preferred: Option<&str>) -> Value {
    changed(|value| {
        value["containers"] = json!(containers);
        match preferred {
            Some(name) => value["defaultContainer"] = json!(name),
            None => {
                value.as_object_mut().unwrap().remove("defaultContainer");
            }
        }
    })
}

/// What Amnezia writes into a `.conf` file for the configuration of a link.
fn as_file(config: &str) -> String {
    config
        .replace(PLACEHOLDERS, "1.1.1.1, 1.0.0.1")
        .replace("DNS =", "MTU = 1376\nDNS =")
}

#[test]
fn wireguard_and_amneziawg_are_imported_and_nothing_else() {
    for (name, protocol) in [
        ("amnezia-awg", Some("awg")),
        ("amnezia-awg2", Some("awg")),
        ("amnezia-wireguard", Some("wireguard")),
        ("amnezia-openvpn", None),
        ("amnezia-openvpn-cloak", None),
        ("amnezia-shadowsocks", None),
        ("amnezia-xray", None),
        ("amnezia-ssxray", None),
        ("amnezia-ipsec", None),
        ("none", None),
        ("", None),
    ] {
        assert_eq!(supported_protocol(name), protocol, "{name}");
    }
    let openvpn = with_containers(
        vec![container("amnezia-openvpn", "openvpn", "client")],
        None,
    );
    assert_eq!(refusal(&exported(&openvpn)), Refusal::OtherProtocol);
    for scheme in ["vless://", "VMESS://", "trojan://", "ss://", "ssd://"] {
        assert_eq!(
            refusal(&format!("{scheme}abc@host:1")),
            Refusal::OtherProtocol
        );
    }
}

#[test]
fn a_wireguard_link_gives_the_tunnel_of_its_configuration() {
    let expected = imported(&as_file(WIREGUARD));
    assert_eq!(expected.profile.amnezia, None);
    assert_eq!(expected.credentials.as_bytes().len(), 65);
    let link = with_containers(vec![wireguard(WIREGUARD)], Some("amnezia-wireguard"));
    for input in [exported(&link), encoded(link.to_string().as_bytes())] {
        assert_same(&imported(&input), &expected);
    }
}

#[test]
fn the_text_decides_the_protocol_and_not_the_container() {
    for (version, _, config) in versions() {
        let link = with_containers(vec![wireguard(&config)], None);
        let expected = imported(&as_file(&config));
        assert!(expected.profile.amnezia.is_some(), "{version}");
        assert_same(&imported(&exported(&link)), &expected);
    }
}

#[test]
fn wireguard_and_amneziawg_have_the_same_rank_in_a_link() {
    let (_, _, config) = &versions()[0];
    let awg = || container("amnezia-awg", "awg", config);
    let openvpn = || container("amnezia-openvpn", "openvpn", "client");
    let endpoint = |value: &Value| imported(&exported(value)).profile.endpoint_host;
    for containers in [
        vec![awg(), wireguard(WIREGUARD)],
        vec![wireguard(WIREGUARD), awg()],
        vec![openvpn(), wireguard(WIREGUARD), awg()],
    ] {
        let link = |preferred| with_containers(containers.clone(), preferred);
        assert_eq!(endpoint(&link(Some("amnezia-wireguard"))), "192.0.2.30");
        assert_eq!(endpoint(&link(Some("amnezia-awg"))), "192.0.2.10");
        for unusable in [None, Some("amnezia-openvpn")] {
            assert_eq!(refusal(&exported(&link(unusable))), Refusal::Ambiguous);
        }
    }
    for preferred in [None, Some("amnezia-openvpn"), Some("amnezia-wireguard")] {
        let link = with_containers(vec![openvpn(), wireguard(WIREGUARD)], preferred);
        assert_eq!(endpoint(&link), "192.0.2.30");
    }
}

#[test]
fn a_wireguard_container_does_not_open_a_refused_link() {
    for (field, reason) in ADMIN_FIELDS
        .iter()
        .map(|field| (field, Refusal::AdminLink))
        .chain(
            SERVICE_FIELDS
                .iter()
                .map(|field| (field, Refusal::Subscription)),
        )
    {
        let mut link = with_containers(vec![wireguard(WIREGUARD)], Some("amnezia-wireguard"));
        imported(&exported(&link));
        link[*field] = json!("canary");
        assert_eq!(refusal(&exported(&link)), reason, "{field}");
    }
}

#[test]
fn text_that_is_not_a_link_keeps_its_error() {
    for (input, error) in [
        ("", ImportError::Sections),
        ("hello", ImportError::Structure(1)),
        ("aGVsbG8gd29ybGQ", ImportError::Structure(1)),
        ("vpn", ImportError::Structure(1)),
        ("MTU=1420", ImportError::Structure(1)),
        ("\u{e9}\u{e9}\u{e9}\u{e9}://", ImportError::Structure(1)),
    ] {
        assert_eq!(text(input.as_bytes()).err(), Some(error), "{input}");
    }
    // An array, and an object that is cut off.
    for payload in ["[1, 2]", "{\"containers\": ["] {
        let bare = URL_SAFE_NO_PAD.encode(payload);
        let error = text(bare.as_bytes()).err();
        assert_eq!(error, Some(ImportError::Structure(1)));
        assert_eq!(refusal(&format!("vpn://{bare}")), Refusal::Damaged);
    }
    assert_eq!(refusal("vpn://"), Refusal::Damaged);
    assert_eq!(refusal("vpn://vpn://e30"), Refusal::Damaged);
    assert_eq!(refusal("vpn://+/+/"), Refusal::Damaged);
}

#[test]
fn a_link_must_unpack_to_exactly_what_it_says() {
    let (_, name, config) = &versions()[0];
    let value = connection_json(name, config).to_string();
    let payload = qt_compress(value.as_bytes());
    imported(&encoded(&payload));
    let with_size = |size: u32| [&size.to_be_bytes(), &payload[4..]].concat();
    let size = u32::try_from(value.len()).unwrap();
    let mut checksum = payload.clone();
    *checksum.last_mut().unwrap() ^= 1;
    for damaged in [
        with_size(size - 1),
        with_size(size + 1),
        with_size(0),
        with_size(u32::MAX),
        checksum,
        [&payload[..], b"\0"].concat(),
        [&payload[..], &payload[4..]].concat(),
        payload[..4].to_vec(),
        payload[..3].to_vec(),
    ] {
        assert_eq!(refusal(&encoded(&damaged)), Refusal::Damaged);
    }
    for end in 0..payload.len() {
        assert_eq!(refusal(&encoded(&payload[..end])), Refusal::Damaged);
    }
    // The keys of Amnezia's service have a mark in place of the size, and padding.
    let key = json!({"config_version": 2, "auth_data": {"api_key": "k"}}).to_string();
    let mut key = qt_compress(key.as_bytes());
    key[..4].copy_from_slice(&SERVICE_KEY_MARK.to_be_bytes());
    let key = format!("vpn://{}", URL_SAFE.encode(&key));
    assert_eq!(refusal(&key), Refusal::Subscription);
}

#[test]
fn a_bomb_stops_at_the_limit_whatever_size_it_claims() {
    let bomb = qt_compress(&vec![b' '; 24 * 1024 * 1024]);
    assert!(bomb.len() < MAX_INPUT_BYTES / 2);
    for claimed in [bomb[..4].to_vec(), vec![0; 4], vec![0, 0, 0, 0xff]] {
        let bomb = [&claimed[..], &bomb[4..]].concat();
        assert_eq!(refusal(&encoded(&bomb)), Refusal::TooLarge);
    }
    let padded = |size: usize| {
        let mut text = connection_json("amnezia-awg", &versions()[0].2).to_string();
        text.push_str(&" ".repeat(size - text.len()));
        encoded(&qt_compress(text.as_bytes()))
    };
    imported(&padded(MAX_INFLATED_BYTES));
    assert_eq!(refusal(&padded(MAX_INFLATED_BYTES + 1)), Refusal::TooLarge);
    // The configuration itself has the limit of any other input.
    let long = format!("{}#{}", versions()[0].2, " ".repeat(MAX_INPUT_BYTES));
    let long = connection_json("amnezia-awg", &long);
    assert_eq!(refusal(&exported(&long)), Refusal::TooLarge);
}

#[test]
fn repeated_names_and_deep_nesting_are_refused_anywhere() {
    let (_, name, config) = &versions()[0];
    let json = connection_json(name, config).to_string();
    let with = |extra: &str| {
        encoded(&qt_compress(
            json.replacen('{', &format!("{{{extra},"), 1).as_bytes(),
        ))
    };
    imported(&with("\"extra\":{\"a\":[1,{\"b\":2}]}"));
    for extra in [
        "\"dns1\":\"9.9.9.9\"".to_owned(),
        "\"dn\\u00731\":\"9.9.9.9\"".to_owned(),
        "\"extra\":{\"a\":[{\"b\":1,\"b\":1}]}".to_owned(),
        format!("\"extra\":{}{}", "[".repeat(16), "]".repeat(16)),
        format!("\"extra\":{}{}", "[".repeat(100_000), "]".repeat(100_000)),
        format!(
            "\"extra\":{}1{}",
            "{\"a\":".repeat(20_000),
            "}".repeat(20_000)
        ),
        "\"extra\":".to_owned() + &"[".repeat(100_000),
    ] {
        assert_eq!(refusal(&with(&extra)), Refusal::Damaged);
    }
    // The text inside `last_config` follows the same rules.
    for inner in [
        "{\"config\":\"a\",\"config\":\"b\"}",
        "[]",
        "{",
        "\"\\\"{}\\\"\"",
    ] {
        let value = changed(|value| {
            value["containers"][0]["awg"]["last_config"] = json!(inner);
        });
        assert_eq!(refusal(&exported(&value)), Refusal::Damaged);
    }
}

#[test]
fn secrets_of_a_server_appear_in_no_error() {
    let secret = |index: usize| format!("canary-{index}\\n\u{e9}");
    let admin = changed(|value| {
        value["hostName"] = json!(secret(0));
        value["userName"] = json!(secret(1));
        value["password"] = json!(secret(2));
        value["port"] = json!(secret(3));
        value["containers"][0]["awg"]["server_priv_key"] = json!(secret(4));
    });
    let subscription = json!({
        "config_version": 2,
        "api_endpoint": secret(5),
        "api_key": secret(6),
        "api_config": {"vpn_key": secret(7), "service_type": secret(8)},
        "auth_data": {"api_key": secret(9)},
    });
    for (value, reason) in [
        (admin, Refusal::AdminLink),
        (subscription, Refusal::Subscription),
    ] {
        let json = value.to_string();
        let cut = &json[..json.len() - 1];
        let twice = json.replacen('{', "{\"password\":\"canary\",\"password\":\"canary\",", 1);
        for (input, reason) in [
            (json.as_str(), reason),
            (cut, Refusal::Damaged),
            (&twice, Refusal::Damaged),
        ] {
            let error = text(encoded(&qt_compress(input.as_bytes())).as_bytes()).err();
            let error = error.expect("refused");
            assert_eq!(Refusal::from(&error), reason);
            let shown = format!("{error} {error:?} {:?}", Refusal::from(&error));
            assert!(!shown.contains("canary"), "{shown}");
        }
    }
}

#[test]
fn an_open_variable_only_matters_in_the_setting_that_failed() {
    let (_, name, config) = &versions()[0];
    let refused = |lines: &str| {
        let config = config.replace("[Peer]\n", &format!("{lines}[Peer]\n"));
        refusal(&exported(&connection_json(name, &config)))
    };
    let mtu = Refusal::InvalidField("MTU", Fault::Wrong);
    for elsewhere in ["PostUp = echo $HOME\n", "# $HOME\n"] {
        assert_eq!(refused(&format!("{elsewhere}MTU = 20\n")), mtu);
        assert_eq!(refused(&format!("MTU = 20\n{elsewhere}")), mtu);
    }
    // The first setting that fails decides.
    assert_eq!(refused("MTU = 20\nS3 = $S3\n"), mtu);
    assert_eq!(refused("S3 = $S3\nMTU = 20\n"), Refusal::Incomplete);
    assert_eq!(refused("MTU = $MTU\n"), Refusal::Incomplete);
    assert_eq!(refused("MTU = 20 # $MTU\n"), mtu);
}

/// The QR codes of a link hold at most this many bytes of it each.
const PART_BYTES: usize = 850;

#[test]
fn parts_of_two_links_never_make_a_link() {
    // As random as real packets, so that the links do not get smaller.
    let packet = |mut state: u32| {
        let bytes = (0..1200).map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            format!("{:02x}", state >> 24)
        });
        format!("<b 0x{}>", bytes.collect::<String>())
    };
    let json = |seed: u32| {
        let (_, name, config) = &versions()[1];
        let (i2, i3) = (packet(seed), packet(seed + 1));
        let config = config.replace("[Peer]\n", &format!("I2 = {i2}\nI3 = {i3}\n[Peer]\n"));
        connection_json(name, &config).to_string()
    };
    let (first, second) = (json(1), json(3));
    // The size that a link gives for itself does not tell these two apart.
    assert_eq!(first.len(), second.len());
    let payloads = [first, second].map(|json| qt_compress(json.as_bytes()));
    let texts = payloads
        .each_ref()
        .map(|payload| encoded(payload).into_bytes());
    let as_link = |parts: &[u8]| encoded(parts);
    let as_text = |parts: &[u8]| str::from_utf8(parts).unwrap().to_owned();
    let mixed = |links: &[Vec<u8>; 2], input: &dyn Fn(&[u8]) -> String| {
        let links = links
            .each_ref()
            .map(|link| link.chunks(PART_BYTES).collect::<Vec<_>>());
        let count = links[0].len();
        assert_eq!(count, links[1].len());
        assert!(count > 2);
        let all = (1 << count) - 1;
        for pick in 0..=all {
            let parts: Vec<u8> = (0..count)
                .flat_map(|i| links[(pick >> i) & 1][i])
                .copied()
                .collect();
            let input = input(&parts);
            if pick == 0 || pick == all {
                imported(&input);
            } else {
                assert_eq!(refusal(&input), Refusal::Damaged, "{pick:b}");
            }
        }
    };
    mixed(&payloads, &as_link);
    mixed(&texts, &as_text);
}

#[test]
fn a_variable_counts_as_open_unless_a_dns_server_can_fill_it() {
    for (line, open) in [
        ("Endpoint = $SERVER_IP_ADDRESS:1", true),
        ("DNS = $PRIMARY_DNS, $SECONDARY_DNS", false),
        ("DNS = $PRIMARY_DNS_2", true),
        ("DNS = 1.1.1.1 # $OTHER", false),
        ("PostUp = echo $dev $", false),
    ] {
        assert_eq!(crate::import::has_open_variable(line), open, "{line}");
    }
}

proptest! {
    #[test]
    fn random_bytes_are_never_accepted(bytes in proptest::collection::vec(any::<u8>(), 0..512)) {
        prop_assert!(text(&bytes).is_err());
        prop_assert!(text(encoded(&bytes).as_bytes()).is_err());
        prop_assert!(text(encoded(&qt_compress(&bytes)).as_bytes()).is_err());
        let object = [&b"{"[..], &bytes].concat();
        prop_assert!(text(encoded(&object).as_bytes()).is_err());
    }

    /// Whatever happens to the JSON of a real link, it is read or refused, but never panics.
    #[test]
    fn damaged_links_are_read_or_refused(
        version in 0..3usize,
        changes in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8),
        cut in any::<prop::sample::Index>(),
    ) {
        let (_, name, config) = &versions()[version];
        let json = connection_json(name, config).to_string().into_bytes();
        let damage = |bytes: &[u8]| {
            let mut bytes = bytes.to_vec();
            for (index, value) in &changes {
                let index = index.index(bytes.len());
                bytes[index] = *value;
            }
            bytes
        };
        let _ = text(encoded(&qt_compress(&damage(&json))).as_bytes());
        let _ = text(encoded(&damage(&json)).as_bytes());
        let _ = text(&damage(exported(&connection_json(name, config)).as_bytes()));
        // The checksum of the zlib stream and the size notice any other text.
        let payload = qt_compress(&json);
        let damaged = damage(&payload);
        if damaged != payload && let Ok(draft) = text(encoded(&damaged).as_bytes()) {
            assert_same(&draft, &imported(&encoded(&payload)));
        }
        let end = cut.index(payload.len());
        prop_assert!(text(encoded(&payload[..end]).as_bytes()).is_err());
    }
}
