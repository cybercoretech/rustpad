# Maintainer: rustpad contributors
pkgname=rustpad
pkgver=0.1.0
pkgrel=1
pkgdesc='A fast, native text editor written in Rust with GTK4 and GtkSourceView'
arch=('x86_64' 'aarch64')
url='https://github.com/cybercoretech/rustpad'
license=('GPL-2.0-or-later')
depends=('gtk4' 'gtksourceview5' 'libadwaita' 'hicolor-icon-theme' 'desktop-file-utils')
makedepends=('cargo' 'rust')
source=("git+$url.git")
sha256sums=('SKIP')

pkgver() {
  cd rustpad
  printf 'r%s.%s' "$(git rev-list --count HEAD)" "$(git rev-parse --short HEAD)"
}

build() {
  cd rustpad
  export CARGO_TARGET_DIR="$srcdir/target"
  cargo build --release --locked
}

package() {
  cd rustpad

  install -Dm755 "$srcdir/target/release/rustpad" "$pkgdir/usr/bin/rustpad"
  install -Dm644 data/io.github.rustpad.desktop \
    "$pkgdir/usr/share/applications/io.github.rustpad.desktop"
  install -Dm644 data/icons/hicolor/scalable/apps/io.github.rustpad.svg \
    "$pkgdir/usr/share/icons/hicolor/scalable/apps/io.github.rustpad.svg"

  install -d "$pkgdir/usr/share/rustpad"
  cp -r data/languages data/styles "$pkgdir/usr/share/rustpad/"

  install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}
