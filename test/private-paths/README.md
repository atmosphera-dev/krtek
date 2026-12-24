# Private paths: Linux test network

Tests a home WireGuard tunnel, Local rules and split DNS beside Mullvad's real
daemon, without an account and without the internet. A check passes on what the
servers received, not on what the client was configured to do.

**Only run this in a disposable VM.** It changes routes, firewall, DNS and
network managers of the machine it runs on.

```
./setup.sh                 # packages, daemon, CLI, engine (as a user with sudo)
sudo ./run.sh all          # build the network, run every question, remove it
sudo ./run.sh 2 3          # only some questions
sudo ./run.sh up           # leave the network up to look around, then: down
```

`PP_WORK` (default `/home/tester/work/private-paths`) holds keys, logs and
`evidence/<time>/`; `PP_BIN` (default `/home/tester/work/bin`) the programs.

## The network

```
 client = the machine itself
  phys1 --- pp-lan1    192.168.1.0/24, gateway + DNS .1, device .20, neighbor .30 --+
  phys2 --- pp-lan2    another LAN with the same addresses -------------------------+-- pp-inet
  management link: exempt from every rule                                           |   web 192.0.2.80
            pp-mullvad 198.51.100.10, stand-in relay, inside 10.64.0.1 -------------+   DNS 192.0.2.53
            pp-home    198.51.100.22, home server, LAN 192.168.50.0/24 -------------+
                       device .20, DNS .53
```

IPv6 runs next to it. Both WireGuard servers accept any inner source address,
so a leaked packet is visible after decryption instead of being dropped.

## Files

| File | What |
|---|---|
| `net.py` | Builds and removes the network, exempts the management link |
| `node.py` | One per namespace: echo and DNS servers, and a log of every packet |
| `probe.py` | Client traffic: one datagram, one connection, or a flood |
| `client.py` | Mullvad's daemon, and a stand-in for Krtek's Linux adapter whose protections can be switched off |
| `check.py` | Reads the servers' logs, keeps the results |
| `forwarder.py` | Throwaway DNS forwarder |
| `nl80211.py` | Reads Wi-Fi names from the kernel |
| `engine/` | One process with one or more GotaTun devices |
| `qNN_*.py` | One question each |

## Adding a leak check

Send traffic, call `leaks(since)`, and expect nothing. Then switch the
protection off in `Krtek` and record the same call with `report.control`, which
fails when the leak is *not* seen. A check without a control proves little.

## Daemon patches

Q4 and Q10 also use `mullvad-daemon-openings` and
`mullvad-daemon-second-device` when `PP_BIN` has them; `setup.sh NAME=PATCH`
builds one. Without them those two checks are noted as not run.
