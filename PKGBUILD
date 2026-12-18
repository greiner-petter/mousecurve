BUILDDIR="$startdir/target/makepkg"

pkgname=mousecurve
pkgver=0.2.0
pkgrel=1
pkgdesc='Userspace mouse acceleration with Raw Accel compatible curves'
arch=('x86_64' 'aarch64')
url='https://github.com/greiner-petter/mousecurve'
license=('MIT')
depends=('gcc-libs' 'glibc' 'glib2' 'gtk4' 'libadwaita' 'systemd-libs')
makedepends=('cargo')

build() {
  cd "$startdir"
  export RUSTUP_TOOLCHAIN=stable
  cargo build --locked --release
}

package() {
  cd "$startdir"
  install -Dm755 target/release/{mousecurve,mousecurved,mousecurvectl} -t "$pkgdir/usr/bin"
  install -Dm644 install/70-mousecurve.rules -t "$pkgdir/usr/lib/udev/rules.d"
  install -dm755 "$pkgdir/usr/lib/systemd/user"
  sed 's|@bindir@|/usr/bin|' install/mousecurve.service.in > "$pkgdir/usr/lib/systemd/user/mousecurve.service"
  install -dm755 "$pkgdir/usr/lib/systemd/user/default.target.wants"
  ln -s ../mousecurve.service "$pkgdir/usr/lib/systemd/user/default.target.wants/mousecurve.service"
  install -Dm644 install/net.greinerpetter.mousecurve.desktop -t "$pkgdir/usr/share/applications"
  install -Dm644 LICENSE -t "$pkgdir/usr/share/licenses/$pkgname"
  local ctl=target/release/mousecurvectl share="$pkgdir/usr/share"
  install -dm755 "$share/bash-completion/completions" "$share/zsh/site-functions" \
    "$share/fish/vendor_completions.d" "$share/man/man1"
  "$ctl" completions bash > "$share/bash-completion/completions/mousecurvectl"
  "$ctl" completions zsh > "$share/zsh/site-functions/_mousecurvectl"
  "$ctl" completions fish > "$share/fish/vendor_completions.d/mousecurvectl.fish"
  "$ctl" manual "$share/man/man1"
}
