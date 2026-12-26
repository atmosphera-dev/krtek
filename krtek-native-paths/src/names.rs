//! Every name and number that Krtek's private paths claim on a Linux system.
//!
//! They must differ from each other, from Mullvad's, and from what Tailscale, Docker and
//! wg-quick use. The tests below hold the values they were compared with.

/// The nftables table of the private paths. `krtek` is the main firewall table.
pub const FIREWALL_TABLE: &str = "krtek-private";

/// The nftables table that says which packets are for a permitted local network. It belongs to the
/// running process: the kernel removes it when that ends, however it ends.
pub const LOCAL_FIREWALL_TABLE: &str = "krtek-private-local";

/// The home WireGuard interface.
pub const TUNNEL_INTERFACE: &str = "krtek-wg";

/// The routing table that holds the private ranges.
pub const ROUTING_TABLE: u32 = 0x6b72;

/// On the home tunnel's outer socket when it goes through Mullvad.
pub const NESTED_CARRIER_MARK: u32 = 0x6b73;

/// Kept for the DNS forwarder: its queries that go into a tunnel, and its queries to the
/// plain network.
pub const DNS_TUNNEL_MARK: u32 = 0x6b74;
pub const DNS_DIRECT_MARK: u32 = 0x6b75;

/// On the home tunnel's outer socket when it goes directly to its server, and on the
/// connection those packets belong to.
///
/// Not Mullvad's own mark, because apps that are excluded from Mullvad carry that one
/// too. They must not be able to pass for the tunnel.
pub const DIRECT_CARRIER_MARK: u32 = 0x6b76;

/// One bit, which that table adds to the mark of the packets it permits. All others are blocked.
pub const LOCAL_MARK_BIT: u32 = 0x1000_0000;

/// Mullvad's routing table, where the outer packets go when they travel through Mullvad.
/// Equal to `mullvad_types::TUNNEL_TABLE_ID`; a test keeps it so.
pub const MULLVAD_ROUTING_TABLE: u32 = 0x6d6f_6c65;

/// Mullvad's numbers only exist on Linux, like the ones here.
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const MARKS: [u32; 4] = [
        NESTED_CARRIER_MARK,
        DNS_TUNNEL_MARK,
        DNS_DIRECT_MARK,
        DIRECT_CARRIER_MARK,
    ];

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
    fn numbers_differ_from_mullvads() {
        /// `talpid_core::split_tunnel::MARK`, the connection mark of excluded apps.
        const EXCLUDED: u32 = 0xf41;
        for number in MARKS.into_iter().chain([ROUTING_TABLE]) {
            assert_ne!(number, mullvad_types::TUNNEL_TABLE_ID);
            assert_ne!(number, mullvad_types::TUNNEL_FWMARK);
            assert_ne!(number, EXCLUDED);
        }
    }

    #[test]
    fn routing_table_is_free() {
        // unspec, compat, default, main, local
        const SYSTEM: [u32; 5] = [0, 252, 253, 254, 255];
        const TAILSCALE: u32 = 52;
        // wg-quick takes the first free number from here on, for its table and its mark.
        const WG_QUICK: u32 = 51820;
        assert!(!SYSTEM.contains(&ROUTING_TABLE));
        assert_ne!(ROUTING_TABLE, TAILSCALE);
        const { assert!(ROUTING_TABLE < WG_QUICK) };
    }

    #[test]
    fn marks_mean_nothing_to_others() {
        const WG_QUICK: u32 = 51820;
        // Tailscale looks at these bits only: 0x40000 is forwarded, 0x80000 bypasses it.
        const TAILSCALE_MASK: u32 = 0xff_0000;
        // Docker's swarm ingress counts up from here, one per published service.
        const DOCKER_SWARM: u32 = 0x100;
        for mark in MARKS {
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
        let others = [mullvad_types::TUNNEL_FWMARK, TAILSCALE_MASK, KUBERNETES];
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
        for own in [FIREWALL_TABLE, LOCAL_FIREWALL_TABLE] {
            assert!(!tables.contains(&own));
            // wg-quick names its table after the interface.
            assert!(!own.starts_with("wg-quick-"));
        }

        let interfaces = ["wg0-mullvad", "tailscale0", "docker0", "wg0"];
        assert!(!interfaces.contains(&TUNNEL_INTERFACE));
        assert!(
            !["br-", "veth", "docker"]
                .iter()
                .any(|prefix| TUNNEL_INTERFACE.starts_with(prefix))
        );
    }

    /// The kernel's limit, with the closing zero.
    #[test]
    fn interface_name_fits() {
        const { assert!(TUNNEL_INTERFACE.len() < 16) };
    }
}
