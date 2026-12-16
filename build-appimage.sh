#!/bin/sh
# Builds Stilltype-x86_64.AppImage with the speech engine inside.
# Fedora needs: sudo dnf install cargo gcc libxkbcommon-devel poppler-utils curl
set -e
cd "$(dirname "$0")"
cargo build --release
tool=linuxdeploy-x86_64.AppImage
[ -x $tool ] || { curl -fLO https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/$tool; chmod +x $tool; }
[ -f piper.tgz ] || curl -fL -o piper.tgz https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_linux_x86_64.tar.gz
rm -rf AppDir
mkdir -p AppDir/usr/share/stilltype
tar xzf piper.tgz -C AppDir/usr/share/stilltype   # piper, espeak-ng and their libraries
# NO_STRIP: linuxdeploy's old strip fails on newer Fedora libraries.
NO_STRIP=1 ./linuxdeploy-x86_64.AppImage --appdir AppDir -e target/release/stilltype -e "$(command -v pdftotext)" -e "$(command -v pdftoppm)" -d stilltype.desktop -i io.stilltype.Stilltype.svg --output appimage
