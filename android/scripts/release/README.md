# Krtek Android releases

These scripts target [atmosphera-dev/krtek](https://github.com/atmosphera-dev/krtek/releases).
Signing is a separate prior release step. They never sign an APK, create a tag,
or publish a draft. A release listing does not guarantee an APK is available.

## Prerequisites

Use Bash, Git, Python 3, GitHub CLI (`gh`), Android SDK command-line tools
(`apkanalyzer` and its Java runtime), and build-tools (`apksigner`). SDK lookup
checks `ANDROID_SDK_ROOT`, then `ANDROID_HOME`, then PATH. SDK paths include
command-line latest/versioned, legacy tools/bin and versioned build-tools.
When the checkout has `.envrc`, GitHub calls run from that checkout using
`direnv exec . gh`; configure/authorize that environment separately. The scripts
do not read or print its secrets. Set `TMPDIR` to your disk-backed scratch directory.

## Create a draft

```bash
android/scripts/release/github-release /path/to/Krtek-<version>.apk [notes-file]
```

Supply the already-signed **OSS production release** APK with exactly that
basename. The version comes from `dist-assets/android-version-name.txt`.
Krtek SemVer releases use `v<version>` tags (for example, `v0.1.0` or
`v0.1.0-beta1`). Legacy CalVer releases use `android/<version>` tags.
The local tag must resolve to the checkout's HEAD, and the same tag must already
exist in the destination repository (`--verify-tag`).
An inherited tag at a different commit is rejected. These checks do not prove
that an arbitrary APK was built from that commit: the release operator remains
responsible for artifact provenance and matching local/remote tag contents.

An owned copy of the APK is checked for the Krtek application ID
`io.github.alexindigo.krtek`, matching version name, non-debuggable manifest,
absence of Play billing permission, and a valid APK signature. Filename and
manifest checks reject known variant mismatches; they do not attest build provenance.
That same copy is uploaded as the sole asset to a **draft** release in
`atmosphera-dev/krtek`. Alpha/beta versions are marked prerelease.
No latest-release flag is set. Notes default to the bundled English notes at
`android/src/main/play/release-notes/en-US/default.txt`; supply a reviewed notes
file for the intended release. Review the draft separately before publishing.
If GitHub fails after creating a draft, inspect that draft before retrying.

`android/scripts/release/release` is a thin alias with exactly the same arguments.
`verify-version-is-release` checks the same version/tag/HEAD contract without
building or signing anything.

## Download and validate

```bash
android/scripts/release/download-release-artifacts <version> /path/to/downloads
```

This downloads only `Krtek-<version>.apk` from the corresponding release tag in
the same Krtek repository. It validates the same package, version and APK signature before
placing the file in the destination. It refuses an existing destination file;
it does not reuse an unchecked cached artifact. Failed downloads/validation leave
no final APK, and owned temporary files are removed on exit.

**APK signature validity is not independent signer identity verification.**
Compare release signer information through a distribution channel you trust.
There is no asserted Krtek fingerprint here, and Mullvad's PGP keys do not
authenticate Krtek APKs. For example, `apksigner verify --print-certs <apk>`
displays certificate information for comparison; it does not establish trust.

## Legacy upstream tooling

`publish-metadata-to-api` is unsupported and exits before filesystem or network
mutation. Krtek has no Mullvad version-metadata publication service or fork-aware
update source; upstream version notices are disabled in Krtek.

`ci/android/build-server` and `ci/buildserver-upload.sh` describe Mullvad's private
CDN/Play/F-Droid fleet. They remain upstream reference material and are not this
Krtek GitHub release route. Do not use them to publish Krtek.

## Synthetic verification

Inside the authorized builder VM, with disk-backed `TMPDIR`:

```bash
python3 -m unittest discover -s android/scripts/tests -p 'test_release_scripts.py'
```

Fixtures stub git, SDK tools, direnv and gh. They make no real release, signing,
authentication or network calls. Real APK/SDK and GitHub behavior need separate
authorized verification; synthetic tests cannot establish signer trust.
