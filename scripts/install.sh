#!/bin/sh
# Installs Claude UI on Linux from the files of a release, without compiling it.
#
#   sh install.sh [version]    such as 0.0.3; the newest one if it is left out
#
# Arch and Debian or Ubuntu get a package of the system, which asks for the password
# of sudo. Any other Linux gets the program in ~/.local, without sudo.
set -eu

releases=https://github.com/GenarLoya/claude-ui-acp/releases

say() { printf '%s\n' "$*"; }
fail() { printf 'Error: %s\n' "$*" >&2; exit 1; }
has() { command -v "$1" >/dev/null 2>&1; }
as_root() {
    if [ "$(id -u)" = 0 ]; then
        "$@"
    elif has sudo; then
        sudo "$@"
    else
        fail "sudo is missing, to run: $*"
    fi
}

download() {
    say "Downloading $1"
    curl -fsSL --retry 3 -o "$folder/$1" "$releases/download/v$version/$1" ||
        fail "cannot download $1 of version $version"
}

# Each file has to be the one that the release lists.
check() {
    for file in "$@"; do
        line=$(grep -E "^[0-9a-f]{64} [ *]$file\$" "$folder/SHA256SUMS") ||
            fail "$file is not in SHA256SUMS"
        (cd "$folder" && printf '%s\n' "$line" | sha256sum -c - >/dev/null) ||
            fail "$file is damaged; try again"
    done
}

install_arch() {
    [ "$(id -u)" != 0 ] || fail "run it as your own user: makepkg refuses root"
    archive=claude-ui_${version}_x86_64.tar.gz
    download PKGBUILD
    download "$archive"
    check PKGBUILD "$archive"
    has fakeroot || as_root pacman -S --needed --noconfirm base-devel
    (cd "$folder" && PKGDEST=$folder makepkg -d)
    as_root pacman -U --noconfirm "$folder"/claude-ui-"$version"-*.pkg.tar*
}

install_debian() {
    package=claude-ui_${version}_amd64.deb
    download "$package"
    check "$package"
    # The user of apt reads the package.
    chmod 755 "$folder"
    as_root apt-get update
    as_root apt-get install -y "$folder/$package"
}

install_home() {
    archive=claude-ui_${version}_x86_64.tar.gz
    download "$archive"
    check "$archive"
    tar -xzf "$folder/$archive" -C "$folder"
    missing=$(ldd "$folder/usr/bin/claude-ui" 2>&1 | grep 'not found' || true)
    [ -z "$missing" ] || fail "this system lacks what the program needs:
$missing"
    bin=$HOME/.local/bin
    share=${XDG_DATA_HOME:-$HOME/.local/share}
    mkdir -p "$bin" "$share/applications" "$share/icons"
    # Not over the old file, which may be running.
    cp "$folder/usr/bin/claude-ui" "$bin/claude-ui.new"
    chmod 755 "$bin/claude-ui.new"
    mv -f "$bin/claude-ui.new" "$bin/claude-ui"
    cp -R "$folder/usr/share/icons/." "$share/icons/"
    sed "s|^Exec=.*|Exec=\"$bin/claude-ui\"|" "$folder/usr/share/applications/claude-ui.desktop" \
        >"$share/applications/claude-ui.desktop"
    case ":$PATH:" in
        *":$bin:"*) ;;
        *) say "Note: $bin is not in your PATH. The menu of applications opens it all the same." ;;
    esac
}

# Runs at the end, so that a download cut short runs nothing.
main() {
    [ "$(uname -s)" = Linux ] || fail "this is for Linux; $releases has the one for Windows"
    [ "$(uname -m)" = x86_64 ] || fail "there are only programs for x86_64, not for $(uname -m)"
    for tool in curl tar sha256sum; do
        has "$tool" || fail "$tool is missing"
    done

    version=${1:-}
    if [ -z "$version" ]; then
        newest=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$releases/latest") ||
            fail "cannot reach GitHub"
        version=${newest##*/}
    fi
    version=${version#v}
    case $version in
        [0-9]*.[0-9]*.[0-9]*) ;;
        *) fail "\"$version\" is not a version" ;;
    esac

    folder=$(mktemp -d)
    trap 'rm -rf "$folder"' EXIT
    trap 'exit 1' HUP INT TERM
    download SHA256SUMS
    if has pacman && has makepkg; then
        install_arch
    elif has apt-get && has dpkg; then
        install_debian
    else
        install_home
    fi

    say "Claude UI $version is installed. Open it from the menu of applications."
    has git || say "It still needs git."
    has node || say "It still needs Node.js."
    has claude || say "It still needs Claude Code: install it, and run \"claude\" once to log in."
}

main "$@"
