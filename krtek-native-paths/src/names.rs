//! Every name and number that Krtek's private paths claim on a Linux system.
//!
//! They must differ from each other, from Mullvad's, and from what Tailscale, Docker and
//! wg-quick use. The tests below hold the values they were compared with.

use std::{
    net::{Ipv4Addr, Ipv6Addr},
    ops::RangeInclusive,
};

/// The nftables table of the private paths. `krtek` is the main firewall table.
pub const FIREWALL_TABLE: &str = "krtek-private";

/// The nftables table that redirects DNS queries to the forwarder. Without a forwarder they would
/// be lost, so this one can be removed by itself.
pub const DNS_FIREWALL_TABLE: &str = "krtek-private-dns";

/// The nftables table that sends questions to the DNS forwarder. It belongs to the running process,
/// since nobody answers after that. What must not get out until there is another one is refused by the
/// table above.
pub const DNS_REDIRECT_TABLE: &str = "krtek-private-redirect";

/// The nftables table that says which packets are for a permitted local network. It belongs to the
/// running process: the kernel removes it when that ends, however it ends.
pub const LOCAL_FIREWALL_TABLE: &str = "krtek-private-local";

/// All of Krtek's interfaces begin with this, also the one to Mullvad.
pub const INTERFACE_PREFIX: &str = "krtek-";

/// The home WireGuard interface.
pub const TUNNEL_INTERFACE: &str = "krtek-wg";

/// The link of the DNS forwarder, for DNS managers that attach servers to a link. They only use one
/// with an address, and this one has no other purpose.
pub const DNS_INTERFACE: &str = "krtek-names";
pub const DNS_INTERFACE_ADDRESS: Ipv4Addr = Ipv4Addr::new(192, 0, 0, 54);

/// The system's DNS server while there is a forwarder. A loopback address, because that is what
/// DNS managers and container engines know as a server on this machine.
pub const DNS_ADDRESS: Ipv4Addr = Ipv4Addr::new(127, 0, 10, 53);

/// Where the forwarder gets queries that were sent to another server. Forwarded packets can't be
/// redirected to a loopback address. The first is from a block that is reserved for protocols and
/// never routed, the second from a private one with "krtek" in its digits.
///
/// They are on the loopback link. NetworkManager takes the addresses of the forwarder's own link
/// away when it sets DNS there, and does not put all of them back.
pub const DNS_REDIRECT_ADDRESS4: Ipv4Addr = Ipv4Addr::new(192, 0, 0, 53);
pub const DNS_REDIRECT_ADDRESS6: Ipv6Addr = Ipv6Addr::new(0xfd6b, 0x7274, 0x656b, 0, 0, 0, 0, 0x53);

/// Not port 53: another DNS server on this machine may have that one on every address. Outside of
/// the range from which the kernel takes ports for connections.
pub const DNS_REDIRECT_PORT: u16 = 0x6b72;

/// The routing table that holds the private ranges.
pub const ROUTING_TABLE: u32 = 0x6b72;

/// The marks and tables that nobody but Krtek uses, also those that only earlier versions had.
pub const OWN_NUMBERS: RangeInclusive<u32> = 0x6b70..=0x6b7f;

/// On the home tunnel's outer socket when it goes through Mullvad.
pub const NESTED_CARRIER_MARK: u32 = 0x6b73;

/// On the DNS forwarder's queries that follow the routing rules, into a tunnel or to a network
/// that a Local rule permits, and on its queries to the servers of the plain network.
pub const DNS_TUNNEL_MARK: u32 = 0x6b74;
pub const DNS_DIRECT_MARK: u32 = 0x3069;

/// On the forwarder's queries for listed names inside the home tunnel. The server may be a public one
/// that others reach as usual. Only packets with this mark go to it through the tunnel, and they go
/// nowhere else.
pub const DNS_LISTED_MARK: u32 = 0x6b78;

/// The routing table with the way to that server, only for this mark.
pub const DNS_ROUTING_TABLE: u32 = 0x6b78;

/// On connections that were redirected to the forwarder. Never on a packet.
pub const DNS_REDIRECTED_MARK: u32 = 0x6b77;

/// The packets that may go to Mullvad's DNS servers while there is a forwarder: its own, and the
/// lookup of the home server's name.
pub const DNS_MARKS: [u32; 3] = [DNS_TUNNEL_MARK, DNS_DIRECT_MARK, NESTED_CARRIER_MARK];

/// On the home tunnel's outer socket when it goes directly to its server, and on the
/// connection those packets belong to.
///
/// Not Mullvad's own mark, because apps that are excluded from Mullvad carry that one
/// too. They must not be able to pass for the tunnel.
pub const DIRECT_CARRIER_MARK: u32 = 0x306a;

/// The marks of all packets that go past Krtek's tunnels: a block of four numbers, which one routing
/// rule can name. They take the way that they would take without Krtek, also into another VPN.
pub const PAST_KRTEK_MARKS: u32 = 0x3068;
pub const PAST_KRTEK_MASK: u32 = !3;

/// One bit, which that table adds to the mark of the packets it permits. All others are blocked.
pub const LOCAL_MARK_BIT: u32 = 0x1000_0000;

/// The routing table of Krtek's tunnel to Mullvad, where the outer packets go when they travel through Mullvad.
/// Equal to `mullvad_types::TUNNEL_TABLE_ID`; a test keeps it so.
pub const MULLVAD_ROUTING_TABLE: u32 = 0x306b;

/// Mullvad's code puts these on the packets and on the connections of the apps that are excluded from it.
/// Equal to `mullvad_types::TUNNEL_FWMARK` and `talpid_core::split_tunnel::MARK`; a test keeps them
/// so.
pub const EXCLUDED_MARK: u32 = 0x306b;
pub const EXCLUDED_CONNECTION_MARK: u32 = 0x306c;

/// Mullvad's numbers only exist on Linux, like the ones here.
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const MARKS: [u32; 6] = [
        NESTED_CARRIER_MARK,
        DNS_LISTED_MARK,
        DNS_TUNNEL_MARK,
        DNS_DIRECT_MARK,
        DNS_REDIRECTED_MARK,
        DIRECT_CARRIER_MARK,
    ];

    /// What the Mullvad VPN app uses, which runs beside Krtek. The numbers in Mullvad's code were
    /// changed, and could come back with a merge from upstream.
    mod mullvad_vpn {
        pub const TABLE_AND_MARK: u32 = 0x6d6f_6c65;
        pub const EXCLUDED_CONNECTION_MARK: u32 = 0xf41;
    }

    const INTERFACES: [&str; 2] = [TUNNEL_INTERFACE, DNS_INTERFACE];

    #[test]
    fn numbers_differ_from_each_other() {
        let numbers: HashSet<u32> = MARKS.into_iter().chain([ROUTING_TABLE]).collect();
        assert_eq!(numbers.len(), MARKS.len() + 1);
    }

    #[test]
    fn mullvads_table_is_the_one_mullvad_uses() {
        assert_eq!(MULLVAD_ROUTING_TABLE, mullvad_types::TUNNEL_TABLE_ID);
    }

    #[test]
    fn excluded_apps_have_the_marks_that_mullvad_gives_them() {
        assert_eq!(EXCLUDED_MARK, mullvad_types::TUNNEL_FWMARK);
        assert_eq!(EXCLUDED_CONNECTION_MARK, talpid_core::split_tunnel::MARK);
    }

    #[test]
    fn exactly_what_goes_past_krtek_has_a_mark_from_that_block() {
        assert_eq!(PAST_KRTEK_MASK, talpid_routing::FWMARK_MASK);
        let is_past = |mark: u32| mark & PAST_KRTEK_MASK == PAST_KRTEK_MARKS;
        for mark in MARKS
            .into_iter()
            .chain([0, EXCLUDED_MARK, EXCLUDED_CONNECTION_MARK])
        {
            let expected = [EXCLUDED_MARK, DIRECT_CARRIER_MARK, DNS_DIRECT_MARK].contains(&mark);
            assert_eq!(is_past(mark), expected, "{mark:x}");
        }
    }

    #[test]
    fn a_mark_and_its_table_have_the_same_number_on_purpose() {
        assert_eq!(DNS_LISTED_MARK, DNS_ROUTING_TABLE);
        const { assert!(DNS_ROUTING_TABLE != ROUTING_TABLE) };
    }

    #[test]
    fn numbers_differ_from_mullvads() {
        for number in MARKS.into_iter().chain([ROUTING_TABLE]) {
            assert_ne!(number, mullvad_types::TUNNEL_TABLE_ID);
            assert_ne!(number, mullvad_types::TUNNEL_FWMARK);
            assert_ne!(number, EXCLUDED_CONNECTION_MARK);
        }
    }

    #[test]
    fn no_number_is_one_of_the_mullvad_vpn_app() {
        let in_mullvads_code = [
            mullvad_types::TUNNEL_TABLE_ID,
            mullvad_types::TUNNEL_FWMARK,
            talpid_core::split_tunnel::MARK,
        ];
        let own = MARKS.into_iter().chain([ROUTING_TABLE]);
        for number in own.chain(in_mullvads_code) {
            assert_ne!(number, mullvad_vpn::TABLE_AND_MARK);
            assert_ne!(number, mullvad_vpn::EXCLUDED_CONNECTION_MARK);
        }
    }

    #[test]
    fn routing_table_is_free() {
        // unspec, compat, default, main, local
        const SYSTEM: [u32; 5] = [0, 252, 253, 254, 255];
        const TAILSCALE: u32 = 52;
        // wg-quick takes the first free number from here on, for its table and its mark.
        const WG_QUICK: u32 = 51820;
        for table in [ROUTING_TABLE, DNS_ROUTING_TABLE, MULLVAD_ROUTING_TABLE] {
            assert!(!SYSTEM.contains(&table));
            assert_ne!(table, TAILSCALE);
            assert!(table < WG_QUICK);
        }
    }

    #[test]
    fn marks_mean_nothing_to_others() {
        const WG_QUICK: u32 = 51820;
        // Tailscale looks at these bits only: 0x40000 is forwarded, 0x80000 bypasses it.
        const TAILSCALE_MASK: u32 = 0xff_0000;
        // Docker's swarm ingress counts up from here, one per published service.
        const DOCKER_SWARM: u32 = 0x100;
        let of_excluded = [EXCLUDED_MARK, EXCLUDED_CONNECTION_MARK];
        for mark in MARKS.into_iter().chain(of_excluded) {
            assert!(mark < WG_QUICK);
            assert_eq!(mark & TAILSCALE_MASK, 0);
            assert!(mark > DOCKER_SWARM + 10_000);
        }
    }

    #[test]
    fn the_bit_for_local_networks_is_in_no_other_mark() {
        const TAILSCALE_MASK: u32 = 0xff_0000;
        // Of packets that it masquerades or drops.
        const KUBERNETES: u32 = 0xc000;
        assert_eq!(LOCAL_MARK_BIT.count_ones(), 1);
        assert_eq!((EXCLUDED_MARK | EXCLUDED_CONNECTION_MARK) & KUBERNETES, 0);
        let others = [
            EXCLUDED_MARK,
            mullvad_vpn::TABLE_AND_MARK,
            TAILSCALE_MASK,
            KUBERNETES,
        ];
        for mark in MARKS.into_iter().chain(others) {
            assert_eq!(mark & LOCAL_MARK_BIT, 0, "{mark:x}");
        }
    }

    #[test]
    fn names_are_free() {
        let tables = [
            "mullvad",
            "krtek",
            "filter",
            "nat",
            "docker-bridges",
            "firewalld",
        ];
        for own in [
            FIREWALL_TABLE,
            DNS_FIREWALL_TABLE,
            DNS_REDIRECT_TABLE,
            LOCAL_FIREWALL_TABLE,
        ] {
            assert!(!tables.contains(&own));
            // wg-quick names its table after the interface.
            assert!(!own.starts_with("wg-quick-"));
        }

        let interfaces = ["wg0-mullvad", "tailscale0", "docker0", "wg0"];
        for own in INTERFACES {
            assert!(!interfaces.contains(&own));
            let containers = ["br-", "veth", "docker"];
            assert!(!containers.iter().any(|prefix| own.starts_with(prefix)));
        }
    }

    #[test]
    fn the_port_for_redirected_queries_is_not_one_of_a_connection() {
        const FIRST_OF_CONNECTIONS: u16 = 32768;
        const { assert!(DNS_REDIRECT_PORT > 1023 && DNS_REDIRECT_PORT < FIRST_OF_CONNECTIONS) };
    }

    /// Otherwise NetworkManager offers to disconnect a tunnel, which takes away its addresses and routes.
    /// It has to leave the DNS link alone in another way: the service can set DNS there through it.
    #[test]
    fn network_manager_ignores_the_tunnels_and_nothing_else() {
        const SETTINGS: &str = include_str!("../../dist-assets/linux/networkmanager.conf");
        // The second tunnel is there for names with a number.
        let tunnels = ["krtek-mullvad", TUNNEL_INTERFACE, "krtek-wg2"];
        let others = [DNS_INTERFACE, "mullvad-dns", "wg0", "krtek"];
        let lists = ["unmanaged-devices+=", "match-device="];
        let is_covered = |list: &str, name: &str| {
            list.split(';').any(|device| {
                let pattern = device.strip_prefix("interface-name:").unwrap();
                match pattern.strip_suffix('*') {
                    Some(start) => name.starts_with(start),
                    None => name == pattern,
                }
            })
        };
        for key in lists {
            let list = SETTINGS.lines().find_map(|line| line.strip_prefix(key));
            let list = list.unwrap_or_else(|| panic!("{key} is missing"));
            assert!(tunnels.iter().all(|name| is_covered(list, name)), "{key}");
            assert!(!others.iter().any(|name| is_covered(list, name)), "{key}");
        }
        let dns_link = format!("match-device=interface-name:{DNS_INTERFACE}\nmanaged=1\n");
        assert!(SETTINGS.contains(&dns_link));
    }

    /// The kernel's limit, with the closing zero.
    #[test]
    fn interface_name_fits() {
        assert!(INTERFACES.iter().all(|name| name.len() < 16));
        assert!(
            INTERFACES
                .iter()
                .all(|name| name.starts_with(INTERFACE_PREFIX))
        );
    }
}
