BUILDDIR="$startdir/target/makepkg"

pkgname=mousecurve
pkgver=0.4.0
pkgrel=1
pkgdesc='Mouse acceleration for Linux, in the kernel through HID-BPF'
arch=('x86_64' 'aarch64')
url='https://github.com/greiner-petter/mousecurve'
license=('MIT')
depends=('gcc-libs' 'glibc' 'glib2' 'gtk4' 'libadwaita' 'systemd-libs' 'libbpf' 'libnotify')
makedepends=('cargo' 'clang')
install=install/mousecurve.install

build() {
  cd "$startdir"
  export RUSTUP_TOOLCHAIN=stable
  cargo build --locked --release
}

package() {
  cd "$startdir"
  local system="$pkgdir/usr/lib/systemd/system"
  local user="$pkgdir/usr/lib/systemd/user"
  install -Dm755 target/release/{mousecurve,mousecurvectl} -t "$pkgdir/usr/bin"
  install -Dm755 target/release/mousecurve-engine -t "$pkgdir/usr/lib/udev"
  install -Dm644 install/70-mousecurve.rules -t "$pkgdir/usr/lib/udev/rules.d"
  install -Dm644 install/mousecurve-seat.{service,path} -t "$system"
  install -Dm644 install/mousecurve.{service,path} -t "$user"
  install -Dm644 install/net.greinerpetter.mousecurve.desktop -t "$pkgdir/usr/share/applications"
  install -Dm644 LICENSE -t "$pkgdir/usr/share/licenses/$pkgname"
  install -dm755 "$user"/{default,graphical-session}.target.wants
  ln -s ../mousecurve.service ../mousecurve.path "$user/default.target.wants/"
  ln -s ../mousecurve.service "$user/graphical-session.target.wants/"
  install -dm755 "$system/paths.target.wants"
  ln -s ../mousecurve-seat.path "$system/paths.target.wants/"
  install -Dm644 install/completions/mousecurvectl.bash "$pkgdir/usr/share/bash-completion/completions/mousecurvectl"
  install -Dm644 install/completions/_mousecurvectl -t "$pkgdir/usr/share/zsh/site-functions"
  install -Dm644 install/completions/mousecurvectl.fish -t "$pkgdir/usr/share/fish/vendor_completions.d"
}
