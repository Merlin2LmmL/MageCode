#!/bin/sh
# Installs the latest MageCode release into ~/.local/bin.
set -eu

url=${MAGECODE_URL:-https://github.com/Merlin2LmmL/MageCode/releases/latest/download}
bin=${MAGECODE_BIN:-$HOME/.local/bin}
name=magecode-x86_64-linux

if [ "$(uname -s)-$(uname -m)" != "Linux-x86_64" ]; then
    echo "There is only a build for 64-bit Intel and AMD Linux. See the README to build it yourself." >&2
    exit 1
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"

echo "Downloading MageCode..."
curl -fsSL -O "$url/$name.tar.gz" -O "$url/$name.tar.gz.sha256"
sha256sum -c --quiet "$name.tar.gz.sha256"
tar -xzf "$name.tar.gz"
install -Dm755 "$name/magecode" "$bin/magecode"

# A shorter name, unless something else already uses it.
if [ ! -e "$bin/mgc" ] && ! command -v mgc >/dev/null 2>&1; then
    ln -s magecode "$bin/mgc"
fi

echo "Installed to $bin/magecode"
case ":$PATH:" in
    *":$bin:"*) echo "Run it with: magecode <file>" ;;
    *) echo "Add $bin to your PATH, then run: magecode <file>" ;;
esac
