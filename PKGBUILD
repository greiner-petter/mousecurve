BUILDDIR="$startdir/target/makepkg"

pkgname=mousecurve
pkgver=0.3.0
pkgrel=1
pkgdesc='Mouse acceleration in the kernel through HID-BPF, with Raw Accel compatible curves'
arch=('x86_64' 'aarch64')
url='https://github.com/greiner-petter/mousecurve'
license=('MIT')
depends=('gcc-libs' 'glibc' 'glib2' 'gtk4' 'libadwaita' 'systemd-libs' 'libbpf')
makedepends=('cargo' 'clang')

build() {
  cd "$startdir"
  export RUSTUP_TOOLCHAIN=stable
  cargo build --locked --release
}

package() {
  cd "$startdir"
  local libexec=/usr/lib/mousecurve
  local fill="s|@bindir@|/usr/bin|;s|@libexecdir@|$libexec|"
  install -Dm755 target/release/{mousecurve,mousecurvectl} -t "$pkgdir/usr/bin"
  install -Dm755 target/release/mousecurve-engine -t "$pkgdir$libexec"
  install -dm755 "$pkgdir/usr/lib/udev/rules.d" "$pkgdir/usr/share/libalpm/hooks" \
    "$pkgdir/usr/lib/systemd/user/default.target.wants"
  sed "$fill" install/70-mousecurve.rules.in > "$pkgdir/usr/lib/udev/rules.d/70-mousecurve.rules"
  sed "$fill" install/mousecurve-attach.hook.in > "$pkgdir/usr/share/libalpm/hooks/mousecurve-attach.hook"
  sed "$fill" install/mousecurve-detach.hook.in > "$pkgdir/usr/share/libalpm/hooks/mousecurve-detach.hook"
  sed "$fill" install/mousecurve.service.in > "$pkgdir/usr/lib/systemd/user/mousecurve.service"
  install -Dm644 install/mousecurve.path -t "$pkgdir/usr/lib/systemd/user"
  ln -s ../mousecurve.service "$pkgdir/usr/lib/systemd/user/default.target.wants/mousecurve.service"
  ln -s ../mousecurve.path "$pkgdir/usr/lib/systemd/user/default.target.wants/mousecurve.path"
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
