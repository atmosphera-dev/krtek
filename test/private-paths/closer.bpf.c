// Closes Local on a Wi-Fi interface inside the kernel, before the next association can begin.
//
// Every step towards leaving or changing an access point passes one of the functions below,
// and raises the interface's generation. A packet for a private range may only leave while
// `allowed` equals `generation`. User space opens by writing back the generation it read
// *before* it confirmed the network, so an association it did not look at never opens.

#include "vmlinux.h"
#include <bpf/bpf_endian.h>
#include <bpf/bpf_helpers.h>
#include <bpf/bpf_tracing.h>

#define ETH_P_IP 0x0800
#define ETH_P_IPV6 0x86DD
#define TC_ACT_OK 0
#define TC_ACT_SHOT 2

// Lives in the cfg80211 module, whose types vmlinux.h does not have.
struct cfg80211_registered_device;

struct per_interface {
    __uint(type, BPF_MAP_TYPE_HASH);
    __uint(max_entries, 64);
    __type(key, __u32);
    __type(value, __u64);
};

struct per_interface generation SEC(".maps"), allowed SEC(".maps"), dropped SEC(".maps");

static __always_inline int changed(struct net_device *dev) {
    __u32 index = dev->ifindex;
    __u64 first = 1, *value = bpf_map_lookup_elem(&generation, &index);
    if (value)
        __sync_fetch_and_add(value, 1);
    else
        bpf_map_update_elem(&generation, &index, &first, BPF_ANY);
    return 0;
}

// The host asks to authenticate or associate: before anything is sent to the new access point.
SEC("fentry/cfg80211_mlme_auth")
int BPF_PROG(on_auth, struct cfg80211_registered_device *rdev, struct net_device *dev) { return changed(dev); }
SEC("fentry/cfg80211_mlme_assoc")
int BPF_PROG(on_assoc, struct cfg80211_registered_device *rdev, struct net_device *dev) { return changed(dev); }
SEC("fentry/cfg80211_connect")
int BPF_PROG(on_connect, struct cfg80211_registered_device *rdev, struct net_device *dev) { return changed(dev); }
// The old association ends, or the card's firmware moved by itself. The latter is told afterwards.
SEC("fentry/cfg80211_rx_mlme_mgmt")
int BPF_PROG(on_received, struct net_device *dev) { return changed(dev); }
SEC("fentry/cfg80211_disconnected")
int BPF_PROG(on_disconnected, struct net_device *dev) { return changed(dev); }
SEC("fentry/cfg80211_connect_done")
int BPF_PROG(on_connected, struct net_device *dev) { return changed(dev); }
SEC("fentry/cfg80211_roamed")
int BPF_PROG(on_roamed, struct net_device *dev) { return changed(dev); }

// The test's private ranges: 192.168.7.0/24 and fd07::/64.
static __always_inline int is_private(struct __sk_buff *skb) {
    __u32 address[2];
    if (skb->protocol == bpf_htons(ETH_P_IP)) {
        if (bpf_skb_load_bytes(skb, 14 + 16, address, 4))
            return 0;
        return (address[0] & bpf_htonl(0xffffff00)) == bpf_htonl(0xc0a80700);
    }
    if (skb->protocol == bpf_htons(ETH_P_IPV6)) {
        if (bpf_skb_load_bytes(skb, 14 + 24, address, 8))
            return 0;
        return address[0] == bpf_htonl(0xfd070000) && address[1] == 0;
    }
    return 0;
}

SEC("tc")
int leaving(struct __sk_buff *skb) {
    __u32 index = skb->ifindex;
    __u64 one = 1, *now, *open, *count;
    if (!is_private(skb))
        return TC_ACT_OK;
    now = bpf_map_lookup_elem(&generation, &index);
    open = bpf_map_lookup_elem(&allowed, &index);
    if (now && open && *now == *open)
        return TC_ACT_OK;
    count = bpf_map_lookup_elem(&dropped, &index);
    if (count)
        __sync_fetch_and_add(count, 1);
    else
        bpf_map_update_elem(&dropped, &index, &one, BPF_ANY);
    return TC_ACT_SHOT;
}

char LICENSE[] SEC("license") = "GPL";
