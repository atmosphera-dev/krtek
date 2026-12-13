# Krtek security policy

Krtek is an independently maintained Android-focused fork of Mullvad VPN.
Krtek maintainers handle reports about this fork. Do not send Krtek bugs,
credentials or signing keys to Mullvad support.

## Reporting vulnerabilities

Try [Krtek's private GitHub vulnerability report](https://github.com/atmosphera-dev/krtek/security/advisories/new).
Private reporting availability has not been verified. If that route is unavailable,
open a minimal [Krtek issue](https://github.com/atmosphera-dev/krtek/issues/new)
requesting a private security contact, without vulnerability details, logs,
credentials or proof-of-concept material. Share sensitive details only after a
private channel is established. Ordinary public bug reports belong in Krtek issues.

Please avoid disrupting services or other users while researching a report.

## Scope and known limitations

Read the [architecture](docs/architecture.md), [security properties](docs/security.md)
and [known issues](docs/known-issues.md) for the intended boundaries of Mullvad,
Home, Local and split DNS.

The [audit reports](audits/README.md) are retained upstream work. They cover the
revisions and components identified in those reports, not Krtek's additions or
later changes. This repository does not claim an independent audit of Krtek's
Home, Local, split DNS or other fork-specific behavior.
