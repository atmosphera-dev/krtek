#!/usr/bin/env bash
# Makes the package with the Qt app for the distribution that this runs on: Debian, Fedora or Arch. The
# app gets built here, everything else comes from `build.sh --service-files` of the same commit.
# docs/linux-packages.md has the packages that this needs.
#
# KRTEK_APP_BUILD names a build folder to keep for the next time.
#
# Usage: build.sh <krtek-service-files-....tar> <directory for the result>
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/../../.." && pwd)"
service_archive=$(realpath "$1")
mkdir -p "$2"
result=$(realpath "$2")
distribution=$(. /etc/os-release && echo "$ID")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The packaging tools go into other folders.
app_build=$(realpath --canonicalize-missing "${KRTEK_APP_BUILD:-$work/app}")
SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(tr -d '[:space:]' < "$REPO_DIR/dist-assets/desktop-source-date-epoch.txt")}
export SOURCE_DATE_EPOCH
umask 022

mkdir "$work/service"
tar --extract --file "$service_archive" --directory "$work/service"
service_files=$work/service/files
product_version=$(cat "$work/service/product-version")
linux_version=$(cat "$work/service/linux-version")

# App and service compare their versions, so a package never has two different ones.
function check_version {
    local version commit
    version=$(tr -d '[:space:]' < "$REPO_DIR/dist-assets/desktop-product-version.txt")
    commit=$(git -C "$REPO_DIR" rev-parse HEAD 2> /dev/null) || return 0
    if [[ $product_version != "$version" && $product_version != "$version-dev-${commit:0:6}" ]]; then
        echo "The service files are of $product_version, but this is ${commit:0:6}" >&2
        exit 1
    fi
}

function set_modification_times {
    find "$1" -exec touch --no-dereference --date "@$SOURCE_DATE_EPOCH" {} +
}

function build_debian {
    local root=$work/root doc script
    CXXFLAGS=$(dpkg-buildflags --get CXXFLAGS) CPPFLAGS=$(dpkg-buildflags --get CPPFLAGS) \
        LDFLAGS=$(dpkg-buildflags --get LDFLAGS) \
        "$SCRIPT_DIR/app.sh" build "$app_build" "$product_version"
    "$SCRIPT_DIR/app.sh" install "$app_build" "$service_files" "$root"

    # Where zsh looks on Debian.
    mv "$root/usr/share/zsh/site-functions" "$root/usr/share/zsh/vendor-completions"
    doc=$root/usr/share/doc/krtek
    install -D --mode 644 --target-directory "$doc" "$SCRIPT_DIR/debian/copyright"
    printf 'krtek (%s) unstable; urgency=medium\n\n  * See /opt/Krtek/resources/CHANGELOG.md\n\n -- %s  %s\n' \
        "$linux_version" "$(sed -n 's/^Maintainer: //p' "$SCRIPT_DIR/debian/control")" \
        "$(date --utc --rfc-email --date "@$SOURCE_DATE_EPOCH")" | gzip --best --no-name > "$doc/changelog.gz"

    # The libraries, by asking which packages have them. Needs a folder like that of a source package.
    mkdir -p "$work/source/debian" "$root/DEBIAN"
    printf 'Source: krtek\n\nPackage: krtek\nArchitecture: any\n' > "$work/source/debian/control"
    libraries=$(cd "$work/source" && dpkg-shlibdeps -O \
        -e"$root/usr/bin/krtek-gui" -e"$root/usr/bin/krtek" -e"$root/usr/bin/krtek-daemon" \
        -e"$root/usr/bin/krtek-exclude" -e"$root/opt/Krtek/resources/krtek-setup" \
        -e"$root/opt/Krtek/resources/krtek-problem-report" | sed -n 's/^shlibs:Depends=//p')
    [[ -n $libraries ]]

    (cd "$root" && find . -type f -not -path './DEBIAN/*' -printf '%P\0' | sort --zero-terminated \
        | xargs --null md5sum > DEBIAN/md5sums)
    sed -e "s/@VERSION@/$linux_version/" -e "s/@LIBRARIES@/$libraries/" \
        -e "s/@ARCHITECTURE@/$(dpkg --print-architecture)/" \
        -e "s/@SIZE@/$(du --summarize --apparent-size --block-size 1024 --exclude DEBIAN "$root" | cut -f1)/" \
        "$SCRIPT_DIR/debian/control" > "$root/DEBIAN/control"
    for script in preinst:before-install postinst:after-install prerm:before-remove postrm:after-remove; do
        "$SCRIPT_DIR/maintainer-script.sh" "${script#*:}" > "$root/DEBIAN/${script%:*}"
        chmod 755 "$root/DEBIAN/${script%:*}"
    done
    set_modification_times "$root"
    dpkg-deb --root-owner-group -Zxz --build "$root" \
        "$result/Krtek-${product_version}_$(dpkg --print-architecture).deb"
}

function build_fedora {
    local script
    mkdir "$work/maintainer-scripts"
    for script in before-install after-install before-remove after-remove; do
        "$SCRIPT_DIR/maintainer-script.sh" "$script" > "$work/maintainer-scripts/$script.sh"
    done
    # rpm doesn't allow dashes in a version. This is how the package with the Electron app does it.
    rpmbuild -bb --define "_topdir $work/rpm" --define "_rpmdir $work" \
        --define "_build_name_fmt krtek.rpm" \
        --define "krtek_version ${linux_version//-/_}" \
        --define "krtek_product_version $product_version" \
        --define "krtek_date $(LC_ALL=C date --utc --date "@$SOURCE_DATE_EPOCH" '+%a %b %d %Y')" \
        --define "krtek_scripts $SCRIPT_DIR" \
        --define "krtek_app_build $app_build" \
        --define "krtek_service_files $service_files" \
        --define "krtek_maintainer_scripts $work/maintainer-scripts" \
        --define "krtek_license $REPO_DIR/LICENSE.md" \
        "$SCRIPT_DIR/fedora/krtek.spec"
    mv "$work/krtek.rpm" "$result/Krtek-${product_version}_$(uname -m).rpm"
}

function build_arch {
    mkdir "$work/makepkg"
    cp "$SCRIPT_DIR/../arch/krtek.install" "$work/makepkg/"
    sed -e "s/@PKGVER@/$("$SCRIPT_DIR/../arch/build.sh" --arch-version "$linux_version")/" \
        -e "s/@PRODUCT_VERSION@/$product_version/" \
        -e "s|@SCRIPTS@|$SCRIPT_DIR|" -e "s|@APP_BUILD@|$app_build|" \
        -e "s|@SERVICE_FILES@|$service_files|" \
        "$SCRIPT_DIR/arch/PKGBUILD" > "$work/makepkg/PKGBUILD"
    # The dependencies are checked by the build of the app.
    (cd "$work/makepkg" && PKGDEST="$result" makepkg --nodeps)
}

check_version
"build_$distribution"
