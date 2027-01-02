# The state of the connections as JSON

For panels, widgets, plugins and scripts. No login, no library and no gRPC is needed, only the
`krtek` command:

```sh
krtek status --json connections            # one line, then it ends
krtek status --json connections --listen   # one line now, and one for each change
```

Each line is one JSON object with the whole state. It is one line in the output, and is only spread
out here:

```json
{
  "format": 1,
  "service": "connected",
  "service_version": "2026.5",
  "same_version": true,
  "login": "logged_in",
  "lockdown_mode": false,
  "nothing_blocked": null,
  "mullvad": {
    "state": "connected",
    "reason": null,
    "internet_blocked": false,
    "country": "USA",
    "city": "San Jose, CA",
    "hostname": "us-sjc-wg-508",
    "can_connect": false,
    "can_disconnect": true
  },
  "tunnels": [
    {
      "id": "b0b28095-1f34-48e9-b432-7844a81d7ca5",
      "name": null,
      "protocol": "wireguard",
      "enabled": true,
      "state": "paused",
      "problem": null,
      "ranges": "direct",
      "paused_on": { "network": "ethernet", "wifi_name": null, "range": "10.4.0.0/16" },
      "can_connect": false,
      "can_disconnect": true
    }
  ]
}
```

## Fields

| Field | Values |
|---|---|
| `format` | `1`, see [Changes of the format](#changes-of-the-format) |
| `service` | `connected`. `away`: Krtek's system service is not running. `silent`: it doesn't answer. With `away` and `silent`, every other field but `format` is `null`, because nobody knows the present state |
| `service_version` | The version of the service |
| `same_version` | Whether that is the version of the command. After an update it can be another one until the service has been restarted |
| `login` | `logged_in`, `logged_out`, `revoked` (this device was removed from the Mullvad account) |
| `lockdown_mode` | Whether the internet is to be blocked while Mullvad is off |
| `nothing_blocked` | `null` normally. Otherwise **nothing is blocked, whatever the other fields say**: `refused` (the system refuses the firewall), `owned_by_another` (another program holds Krtek's firewall table) |
| `mullvad` | The connection to Mullvad, see below |
| `tunnels` | The user's own tunnels, see below. Empty if there is none |

### `mullvad`

| Field | Values |
|---|---|
| `state` | `disconnected`, `connecting`, `connected`, `disconnecting`, `reconnecting`, `blocking` (on the way to `blocked`), `blocked` (an error, and traffic is blocked), `failed` (an error, and not even blocking has worked) |
| `reason` | The kind of error with `blocked` and `failed`, otherwise `null`: `auth_failed`, `ipv6_unavailable`, `set_firewall_policy_error`, `set_dns_error`, `start_tunnel_error`, `tunnel_parameter_error`, `is_offline`. On Windows and macOS also `split_tunnel_error`, on Windows `create_tunnel_device`, on macOS `need_full_disk_permissions` |
| `internet_blocked` | `true` with `blocked`, and with `disconnected` in lockdown mode |
| `country`, `city`, `hostname` | The Mullvad server, with `connecting` and `connected`. Each can be `null`. It is never the place of the user |
| `can_connect`, `can_disconnect` | Whether `krtek connect` and `krtek disconnect` make sense now. Without a login, `can_connect` is `false`: connecting would only block the internet |

`disconnected` alone doesn't mean that traffic goes out directly. Look at `internet_blocked`, too.

### `tunnels`

A list, because there can be several. Read it as one, also while Krtek allows only one tunnel.

| Field | Values |
|---|---|
| `id` | Text that tells the tunnels apart |
| `name` | The one that the user has given the tunnel, or `null`. Krtek has no names yet. Without one, show the protocol |
| `protocol` | `wireguard`, `amneziawg` |
| `enabled` | Whether the user has turned it on. It can be on and not connected |
| `state` | `off`, `connecting`, `connected`, `paused` (by its conditions, for example at home), `waiting_for_mullvad`, `waiting_for_network`, `failed` (tries again), `no_keys` and `damaged` (it has to be imported again), `unknown` |
| `problem` | Why it doesn't connect, with `connecting` and `failed`. Otherwise `null`: `keys_unreadable`, `server_not_found`, `no_network`, `no_answer`, `system_refused`, `configuration_unusable`, `mullvad_not_connected` |
| `ranges` | Where packets for the ranges of the tunnel go: `tunnel`, `direct` (into the network of this computer, at home; public addresses in them stay blocked), `blocked`, `unprotected` (they should be held and are not), `unknown` |
| `paused_on` | The network that pauses the tunnel, or `null` if it isn't paused or no single one is the reason |
| `can_connect`, `can_disconnect` | Whether `krtek wireguard on` and `krtek wireguard off` make sense now, for either protocol |

`unknown` means that the service hasn't said it. It is not `off`. The service reports the state of
one tunnel and doesn't name it, so with several in its settings all of them are `unknown`. The
commands switch the only tunnel, so with several both `can_` fields are `false`.

`paused_on` has:

| Field | Values |
|---|---|
| `network` | `wifi`, `ethernet`, `any` (only the range counts) |
| `wifi_name` | The name of the Wi-Fi, or `null` for any. One that isn't text is `(bytes ff63616665)` |
| `range` | The range that the address of this computer is in, or `null` |

A Wi-Fi name can tell where somebody lives. Keep it out of logs.

## Listening

- The first line comes when everything has been read. After that there is a line for each change.
- The present line is repeated every 10 seconds, also `away` and `silent`. Without a line for 45
  seconds, the command itself hangs: end it and start it again.
- `silent` comes when the service hasn't answered for 30 seconds. When it answers again, a line with
  `connected` follows.
- **When the connection to the service is lost, the last line is `away`, and the command ends with
  code 0. Start it again**, after a short pause. After an update that is then the new version.
- Started without a service, it waits for one. After 5 minutes it ends with code 0. Start it again.
- When nobody reads the lines any more, it ends.

| Code | Meaning |
|---|---|
| 0 | It ended as described here |
| 1 | An error, with a text in the error output, for example when the service says something that this version doesn't know |
| 2 | This version of `krtek` doesn't have the command |

The output has nothing but these lines. They never hold keys, account numbers, addresses of servers
or other settings.

## Switching

| Command | What it does |
|---|---|
| `krtek connect`, `krtek disconnect` | Mullvad |
| `krtek wireguard on`, `krtek wireguard off` | The user's own tunnel |

Code 0 means that the service has accepted it, not that it has happened. Show what the lines say.

## Changes of the format

New fields and new words for a state can come at any time in format 1. Ignore a field that you don't
know, and show a word that you don't know as an unknown state, never as "disconnected". Removing a
field or changing its meaning makes it format 2.
