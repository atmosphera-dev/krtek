# A stand-in for Krtek's service

Speaks the protos of this repository on a Unix socket, for the tests of the app and for looking at
its pages. It has no tunnel, no network and no files, and nothing in it is a real key or account.

It needs `protoc`, and `grpcio` and `protobuf` for Python. It reads the `.proto` files when it
starts, so there is no generated code.

```sh
./fake-service /run/user/1000/krtek --scene connected     # prints "ready" once it listens
./control /run/user/1000/krtek scenes                     # the names of all scenes
./control /run/user/1000/krtek scene name=tunnel-paused   # shows another one, with events
./self-test
```

With `--now 2026-12-28T12:00:00Z` its clock stands still, so that pictures can be compared.

The socket does not belong to root, so an app needs `--ignore-socket-uid-check`. The app looks for
`/var/run/krtek`.

## What it does like the service

- Every change is an event: settings, tunnel, devices, status of the private networks.
- Changes of private networks compare and set, by meaning. Unknown fields are stored.
- Revisions go up with each change, and start again with each start.
- An import has one draft. A new preview and a confirmation that was saved end it. A change of the tunnel meanwhile
  is a conflict once, and the second confirmation replaces it.
- Names of custom lists and API methods are used once. Errors have the codes of the service.
- `PartitionRelays` compares each server of a small list (`relays.py`) with the question.
- `ConnectTunnel` connects at once. `control ... set name=connect_until value=connecting` stops it
  on the way.

Account `1234123412341234`, voucher `AAAABBBBCCCCDDDD`, used voucher `USEDUSEDUSEDUSED`.

## Directing it

`control <socket> <command> [name=value...]`, or one line of JSON to `<socket>.control` for each
question: `{"do": "fail", "call": "GetSettings", "code": "UNAVAILABLE"}`. The answer is one line, with
`ok` and `value` or `error`. In C++ that is `FakeService` in `tests/support`.

| Command | Values | What it does |
|---|---|---|
| `scenes`, `scene` | `name` | Lists the scenes, starts over with one and gives its last revision |
| `fail` | `call` `code` `message` `details` (base64) `times` | The next calls fail |
| `answer` | `call` `type` `value` `times` `hold` | The next calls get this message, with `hold` when they are released |
| `hold`, `release` | `call` `times` | The next calls wait until they are released |
| `delay` | `call` `seconds` `times` | The next calls take longer |
| `capture` | `call` `seconds` | The next call gets the answer of now, but later or when it is released. Only for calls without content |
| `freeze`, `thaw` | | Nothing is answered or sent |
| `end_streams`, `kill` | | Ends the events, or all of it as a crash |
| `calls` | | The calls and requests since the last question |
| `event`, `upgrade_event` | `value` | Sends an event |
| `change_settings` | `value` | Merges into the settings, with an event |
| `settings` | | The stored settings, as they are written here |
| `set` | `name` `value` | Sets an attribute of `Service`, without an event |
| `policy`, `store_policy` | `value` | The stored private networks as bytes (base64) |
| `expire_draft` | | Forgets the import that waits |

Messages are written as JSON with the names of the protos.

## Adding to it

A scene is a function in `scenes.py` that changes a fresh `Service`. Its first line of text is what
`scenes` shows. A call is a method of `Service` in `service.py` with the name of the call. Without
one, the client gets `UNIMPLEMENTED`.
