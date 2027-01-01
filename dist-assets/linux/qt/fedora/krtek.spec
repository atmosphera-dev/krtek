# Krtek for Fedora. ../build.sh runs this and defines what starts with "krtek_".
Name: krtek
Version: %{krtek_version}
Release: 1
Summary: VPN client for Mullvad and your own WireGuard tunnel
License: GPL-3.0-or-later
URL: https://github.com/atmosphera-dev/krtek
Vendor: Krtek <https://github.com/atmosphera-dev/krtek>
Packager: Krtek <https://github.com/atmosphera-dev/krtek>

# rpm finds the libraries, but not what the app loads while it runs.
Requires: iputils
Requires: procps-ng
Requires: qt6-qtdeclarative%{?_isa}
Requires: qt6-qtimageformats%{?_isa}
Requires: qt6-qtsvg%{?_isa}
Requires: qt6-qtwayland%{?_isa}
Recommends: xdg-desktop-portal

%global debug_package %{nil}
%global _build_id_links none
%global _lto_cflags %{nil}
# Would put the paths of all source files into the program.
%undefine _annotated_build
# The same files on every computer that builds the commit.
%global clamp_mtime_to_source_date_epoch 1
%global use_source_date_epoch_as_buildtime 1
%global _buildhost reproducible

%description
Krtek has a service, the command krtek and a desktop app.

%build
%{krtek_scripts}/app.sh build %{krtek_app_build} %{krtek_product_version}

%install
%{krtek_scripts}/app.sh install %{krtek_app_build} %{krtek_service_files} %{buildroot}
install -D --mode 644 %{krtek_license} %{buildroot}%{_datadir}/licenses/krtek/LICENSE.md

%pre -p /bin/bash -f %{krtek_maintainer_scripts}/before-install.sh

%post -p /bin/bash -f %{krtek_maintainer_scripts}/after-install.sh

%preun -p /bin/bash -f %{krtek_maintainer_scripts}/before-remove.sh

%postun -p /bin/bash -f %{krtek_maintainer_scripts}/after-remove.sh

%files
%dir /opt/Krtek
/opt/Krtek/resources
%{_bindir}/krtek
%{_bindir}/krtek-daemon
%{_bindir}/krtek-exclude
%{_bindir}/krtek-gui
%{_bindir}/krtek-problem-report
%{_prefix}/lib/systemd/system/krtek-daemon.service
%{_prefix}/lib/systemd/system/krtek-early-boot-blocking.service
%{_prefix}/lib/systemd/system/krtek-network-manager.service
%{_prefix}/lib/systemd/network/00-krtek.network
%{_prefix}/lib/NetworkManager/conf.d/krtek.conf
%{_prefix}/lib/NetworkManager/VPN/krtek.name
%{_datadir}/applications/io.github.alexindigo.krtek.desktop
%{_datadir}/bash-completion/completions/krtek
%{_datadir}/dbus-1/system.d/krtek-network-manager.conf
%{_datadir}/fish/vendor_completions.d/krtek.fish
%{_datadir}/icons/hicolor/*/apps/io.github.alexindigo.krtek.png
%{_datadir}/nushell/vendor/autoload/krtek.nu
%{_datadir}/zsh/site-functions/_krtek
%dir %{_datadir}/licenses/krtek
%license %{_datadir}/licenses/krtek/LICENSE.md

%changelog
* %{krtek_date} Krtek <https://github.com/atmosphera-dev/krtek> - %{version}-%{release}
- See /opt/Krtek/resources/CHANGELOG.md
