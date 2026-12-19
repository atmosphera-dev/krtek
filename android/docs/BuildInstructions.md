# Build instructions

This document aims to explain how to build the Mullvad Android app. It's strongly recommended and
primarily supported to build the app using the provided container, as it ensures the correct build
environment.

## Build process

The app uses Gradle to build the app. It also relies on native libraries (`mullvad-daemon`).
Building these are included in the Gradle build process using the [rust-android-gradle](https://github.com/mullvad/rust-android-gradle) plugin.
Building the native libraries requires some specific toolchains and packages to be installed, so
it's recommended to build using the provided build script and container image.

## Build with provided container (recommended)

> __*NOTE:*__ Build with provided container is only supported on Linux and may not work on other
> platforms.

Building the app can easily be done by running the
[containerized-build.sh](../../building/containerized-build.sh) script, which helps using the correct
tag and mounting volumes. The script relies on [podman](https://podman.io/getting-started/installation.html)
by default, however another container runner such as [docker](https://docs.docker.com/get-started/)
can be used by setting the `CONTAINER_RUNNER` environment variable.

### Setup

- Install [podman](https://podman.io/getting-started/installation.html) and make sure it's
  configured to run in rootless mode.

### Debug build
Run the following command to trigger a full debug build:
```bash
../building/containerized-build.sh android
```

### Release build
1. Configure a signing key by following [these instructions](#configure-signing-key).
2. Run the following command to build:
```bash
../building/containerized-build.sh android fullRelease
```
3. Sign the release artifacts using apksigner with the following command:
```bash
apksigner sign --ks app-keys.jks (Krtek-)(version)(.apk|.aab)
```

## Build without the provided container

> __*NOTE:*__ This guide is only supported on Linux and may not work on other platforms, if you are
> using macOS please refer to [macOS build instructions](./BuildInstructions.macos.md)

Building without the provided container requires installing multiple Sdk:s and toolchains, and is
therefore more complex.

### Setup build environment
These steps explain how to manually set up the build environment on a Linux system.

#### 1. Install `protobuf-compiler`
Install a protobuf compiler (version 3 and up), it can be installed on most major Linux distros via
the package name `protobuf-compiler`. An additional package might also be required depending on
Linux distro:
- `protobuf-devel` on Fedora.
- `libprotobuf-dev` on Debian/Ubuntu.

#### 2. Install `gcc`

#### 3. Install Android toolchain

- Install the JDK

  ```bash
  sudo apt install zip openjdk-21-jdk
  ```

- Install the SDK and NDK

  The SDK should be placed in a separate directory, like for example `~/android` or `/opt/android`.
  This directory should be exported as the `$ANDROID_HOME` environment variable.

  Note: if `sdkmanager` fails to find the SDK root path, pass the option `--sdk_root=$ANDROID_HOME`
  to the command below.

  ```bash
  cd /opt/android     # Or some other directory to place the Android SDK
  export ANDROID_HOME=$PWD

  wget https://dl.google.com/android/repository/commandlinetools-linux-13114758_latest.zip
  mkdir -p cmdline-tools
  unzip commandlinetools-linux-13114758_latest.zip -d cmdline-tools-latest
  mv cmdline-tools-latest/cmdline-tools cmdline-tools/latest && rm -d cmdline-tools-latest
  ./cmdline-tools/latest/bin/sdkmanager "platforms;android-37" "build-tools;37.0.0" "platform-tools" "ndk;27.3.13750724"
  ```

#### 4. Install and configure Rust toolchain

- Get the latest **stable** Rust toolchain via [rustup.rs](https://rustup.rs/).

- Configure Android cross-compilation targets and set up linker and archiver. This can be done by setting the following
environment variables:

  Add to `~/.bashrc` or equivalent:
  ```
  export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.3.13750724"
  export NDK_TOOLCHAIN_DIR="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
  export AR_aarch64_linux_android="$NDK_TOOLCHAIN_DIR/llvm-ar"
  export AR_armv7_linux_androideabi="$NDK_TOOLCHAIN_DIR/llvm-ar"
  export AR_x86_64_linux_android="$NDK_TOOLCHAIN_DIR/llvm-ar"
  export AR_i686_linux_android="$NDK_TOOLCHAIN_DIR/llvm-ar"
  export CC_aarch64_linux_android="$NDK_TOOLCHAIN_DIR/aarch64-linux-android26-clang"
  export CC_armv7_linux_androideabi="$NDK_TOOLCHAIN_DIR/armv7a-linux-androideabi26-clang"
  export CC_x86_64_linux_android="$NDK_TOOLCHAIN_DIR/x86_64-linux-android26-clang"
  export CC_i686_linux_android="$NDK_TOOLCHAIN_DIR/i686-linux-android26-clang"
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK_TOOLCHAIN_DIR/aarch64-linux-android26-clang"
  export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$NDK_TOOLCHAIN_DIR/armv7a-linux-androideabi26-clang"
  export CARGO_TARGET_I686_LINUX_ANDROID_LINKER="$NDK_TOOLCHAIN_DIR/i686-linux-android26-clang"
  export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$NDK_TOOLCHAIN_DIR/x86_64-linux-android26-clang"
  ```

- Install Android targets
  ```bash
  ./scripts/setup-rust android
  ```

- (Optional) Run the following to install a git `post-checkout` hook that will automatically
  run the `setup-rust` script when the Rust version specified in the `rust-toolchain.toml` file changes:
  ```bash
  ./scripts/setup-rust install-hook
  ```

### Debug build
Run the following command to build a debug build:
```bash
./gradlew debug
```

### Release build
1. Configure a signing key by following [these instructions](#configure-signing-key).
2. Run the following command to build:
   ```bash
   ./gradlew fullRelease
   ```
3. Sign the release artifacts using apksigner with the following command:
   ```bash
   apksigner sign --ks app-keys.jks (Krtek-)(version)(.apk|.aab)
   ```

## Build using nix devshell
This is supported on Linux (x86_64) as well as macOS (x86_64 and aarch64).

1. Install the nix package manager by following the [official instructions](https://nixos.org/download/).
2. Enable the experimental `nix-command` and `flake` features by following [these instructions](https://nixos.wiki/wiki/flakes).
3. Launch a devshell (in `<repository>/android`) by running:
   ```bash
   nix develop .#android
   ```
4. Build the app as usual by running for example:
   ```bash
   build
   ```
   or
   ```bash
   ./gradlew debug
   ```
   or
   ```bash
   ./gradlew assembleOssProdDebug
   ```

## Configure signing key
Generate a key/keystore named `app-keys.jks` and make sure to write
down the used passwords:
   ```bash
   keytool -genkey -v -keystore app-keys.jks -alias release -keyalg RSA -keysize 4096 -validity 10000
   ```

## Creating an alpha release

Run [prepare-release.sh](../scripts/prepare-release.sh) with the version you want to release.
It prepares the relay list and version files, commits changes, and creates the signed tag.
If the checkout already has that version and a bundled relay list, it keeps the pinned list.
Krtek SemVer releases use `v<version>` tags; legacy CalVer releases use `android/<version>`.

```bash
# Replace `0.1.1-alpha1` with the alpha version you intend to create.
./scripts/prepare-release.sh 0.1.1-alpha1
```

Continue by following the instructions provided by the script.

## Gradle dependency metadata verification lockfile
This lockfile helps ensure the integrity of the Gradle dependencies in the project.

### Update lockfile
When adding or updating dependencies, it's necessary to also update the lockfile. This can be done
in the following way:

1. Run update script:
   ```bash
   ./scripts/lockfile -u
   ```

   If you're on macOS make sure GNU sed is installed. Install with `brew install gnu-sed` and add it to your `PATH` so that it is used instead of the `sed` macOS ships with `PATH="$HOMEBREW_PREFIX/opt/gnu-sed/libexec/gnubin:$PATH"`

2. Check diff before committing.

### Disable during development
This is easiest done by temporarily removing the lockfile:
```bash
rm ./gradle/verification-metadata.xml
```

## Instrumented test runner prerequisites

[`run-instrumented-tests.sh`](../scripts/run-instrumented-tests.sh) requires Bash,
Python 3, `adb` on PATH, and Android SDK command-line tools (`apkanalyzer`, with
its Java runtime). Tool lookup checks `ANDROID_SDK_ROOT`, then `ANDROID_HOME`
(latest, versioned command-line tools, or legacy tools/bin), then PATH.
Provide the matching app/test APKs under `APK_BASE_DIR` (defaults to `android`)
and an existing `REPORT_DIR`. Before any adb call, the runner checks both APK
application IDs and printed XML manifests, including the test runner and its
target package; missing or mismatched artifacts stop the run.

The app ID is `io.github.alexindigo.krtek`, with `.stagemole` for that infra
flavor. App instrumentation uses `io.github.alexindigo.krtek.test`; separate
mockapi/e2e/benchmark modules retain `net.mullvad.mullvadvpn.test.<type>`.
Supported selections remain app/mockapi with oss+prod, e2e with oss+prod or
play+stagemole, and benchmark with oss/play+stagemole. Orchestrated runs need
`ORCHESTRATOR_APK_PATH` and `TEST_SERVICES_APK_PATH`, or explicit
`AUTO_FETCH_TEST_HELPER_APKS=true`. Existing e2e/benchmark account and optional
test arguments are unchanged.

## Gradle properties
Some Gradle properties can be set to simplify development, for the full list see `android/gradle.properties`.
In order to override them, add the properties in `<USER_GRADLE_HOME>/gradle.properties`. See the
[gradle documentation](https://docs.gradle.org/current/userguide/build_environment.html#sec:project_properties)
for more info of the prioritization of properties.

### Override version code and version name
To avoid or override the rust based version generation, the `mullvad.app.config.override.versionCode` and
`mullvad.app.config.override.versionName` properties can be set:
```
mullvad.app.config.override.versionCode=123
mullvad.app.config.override.versionName=1.2.3
```

### In-app version notifications
Upstream version notices are disabled in all Krtek variants until a fork-aware
update source exists. There is no Gradle property override to enable them.

### Run tests highly affected by rate limiting
To avoid being rate limited we avoid running tests sending requests that are highly rate limited
too often. If you want to run these tests you can override the
`mullvad.test.e2e.config.runHighlyRateLimitedTests` Gradle properties. The default value is `false`.

## Reproducible builds

Reproducible builds are a way to verify that the app was built from the exact source code it claims to be built from. When a build is reproducible, compiling the same source code with the same tools will always produce bit-for-bit identical output.

The inherited Android build container pins tools and dependencies to support
reproducibility. The steps below do not establish that a Krtek release has been
verified reproducible; compare the exact source, toolchain and artifact in question.

When building without the container on Linux systems, reproducibility depends on having the exact same versions of system tools (compilers, build tools, etc.) installed. Small differences in tool versions or configurations can lead to different build outputs even when using the same source code.

> **Changes or overrides in `gradle.properties`, such as `mullvad.app.build.cargo.targets`, can affect reproducibility.**

To maximize reproducibility when building without the container:

- Build the app on a **Linux system or virtual machine**.
- Use the exact same versions of all build dependencies as specified in the [Android Dockerfile](../docker/Dockerfile)
  and the setup scripts in [building](../../building) that it runs. This includes for example the Rust toolchain,
  protobuf compiler, and Android SDK and NDK versions.

### How to verify reproducible builds across environments

A simple way to check that a build is reproducible across environments is to build the release version of the app with and without the container and comparing the checksums of the produced APKs.

1. Build the app with the container: `../building/containerized-build.sh android assembleOssProdRelease`
1. Copy the resulting APK to a different folder as it will be overwritten in the following step: `cp app/build/outputs/apk/ossProd/release/app-oss-prod-release-unsigned.apk release-container.apk`
1. Build the app locally without the container: `./gradlew assembleOssProdRelease`
1. Compare the checksums of the two APKs: `sha256sum release-container.apk app/build/outputs/apk/ossProd/release/app-oss-prod-release-unsigned.apk`

## Comparing a Krtek release for reproducibility

1. If a matching APK is available, obtain it from [Krtek releases](https://github.com/atmosphera-dev/krtek/releases). See the [release guide](../scripts/release/README.md) for artifact validation and signer identity limitations.
1. Checkout the release tag: `git checkout android/<version>`
1. Build a release build using our [build instructions](#release-build)
1. Delete the signatures from the two APKs by running `zip -d app-oss-prod-release.apk "META-INF/*"` and `zip -d Krtek-<version>.apk "META-INF/*"`
1. Compare the checksums of the two APKs: `sha256sum app-oss-prod-release.apk Krtek-<version>.apk`. If the checksums are equal the build is reproducible.

### Troubleshooting reproducibility

If two APKs built from the same commit have different checksums the build is not reproducible. This could be because of either:

1. A build dependency on the local system has the wrong version.
1. There is a bug that breaks the build reproducibility.

If you suspect that a bug is causing the build to not be reproducible, please open a GitHub issue.
