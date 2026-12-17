# Build and install from this checkout: makepkg -si

pkgname=mousecurve
pkgver=0.2.0
pkgrel=1
pkgdesc='Userspace mouse acceleration with Raw Accel compatible curves'
arch=('x86_64' 'aarch64')
url='https://github.com/greiner-petter/mousecurve'
license=('MIT')
depends=('gcc-libs' 'glibc' 'glib2' 'gtk4' 'libadwaita' 'systemd-libs')
makedepends=('cargo' 'git')
conflicts=('mousecurve-git')

pkgver() {
  cd "$startdir"
  printf '%s.r%s.g%s' \
    "$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)" \
    "$(git rev-list --count HEAD)" \
    "$(git rev-parse --short=7 HEAD)"
}

build() {
  cd "$startdir"
  export RUSTUP_TOOLCHAIN=stable
  cargo build --locked --release
}

package() {
  cd "$startdir"
  install -Dm755 target/release/mousecurve -t "$pkgdir/usr/bin"
  install -Dm644 packaging/70-mousecurve.rules -t "$pkgdir/usr/lib/udev/rules.d"
  install -Dm644 packaging/mousecurve-modules.conf "$pkgdir/usr/lib/modules-load.d/mousecurve.conf"
  install -Dm644 packaging/mousecurve.service -t "$pkgdir/usr/lib/systemd/user"
  install -dm755 "$pkgdir/usr/lib/systemd/user/default.target.wants"
  ln -s ../mousecurve.service "$pkgdir/usr/lib/systemd/user/default.target.wants/mousecurve.service"
  install -Dm644 packaging/net.greinerpetter.mousecurve.desktop -t "$pkgdir/usr/share/applications"
  install -Dm644 LICENSE -t "$pkgdir/usr/share/licenses/$pkgname"
}
