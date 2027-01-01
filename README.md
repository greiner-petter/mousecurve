# mousecurve

Mouse acceleration for Linux, without compromises. It runs inside the kernel through [HID-BPF](https://docs.kernel.org/hid/hid-bpf.html).

- **No kernel module, no daemon, no virtual mouse.** A small HID-BPF program rewrites each report of your mouse before the rest of the system sees it, so games and desktops get the accelerated movement directly. Nothing has to keep running in the background.
- **Curves and options:** Classic, Natural, Synchronous, Power, Jump, Lookup and Motivity; gain or sensitivity mode; caps; separate horizontal and vertical curves; smoothing; direction ratios, rotation and angle snapping; speed limits and anisotropy.
- **Bring your settings:** import them from Raw Accel or YeetMouse.
- **Per mouse:** DPI (up to 100,000) and polling rate, or leave a mouse as your desktop sets it.
- **Mice only:** trackpads keep the acceleration of your desktop.
- **Per user:** each user has their own curve, and it follows whoever is at the computer.
- **Anti-cheat friendly:** without a kernel module, it works with Easy Anti-Cheat on Linux. It was tested with Fortnite; that is not a promise for every game.

mousecurve is a prerelease. Expect rough edges, and changes to the settings file before 1.0.

## Requirements

- Linux 6.11 or newer, built with HID-BPF (`CONFIG_HID_BPF`). Arch and Fedora kernels have it. After installing, `mousecurvectl status` tells you if yours does not.
- systemd.
- To build: Rust 1.89 or newer, clang 18 or newer, libbpf, GTK 4.14 or newer and libadwaita 1.7 or newer.

## Install

### Arch Linux

```sh
git clone https://github.com/greiner-petter/mousecurve.git
cd mousecurve
makepkg -si
```

To update, run `git pull` and `makepkg -si` again. To remove it: `sudo pacman -R mousecurve`.

Debian, Ubuntu and Fedora can build a `.deb` or `.rpm` from source. These are experimental: nobody has tried them on those distributions yet, and reports are welcome.

<details>
<summary>Debian and Ubuntu (experimental)</summary>

Needs Debian 13 or Ubuntu 25.04 or newer, for libadwaita 1.7.

```sh
sudo apt install build-essential clang pkg-config libbpf-dev libelf-dev zlib1g-dev libsystemd-dev libgtk-4-dev libadwaita-1-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
cargo install cargo-deb

git clone https://github.com/greiner-petter/mousecurve.git
cd mousecurve
cargo deb
sudo apt install ./target/debian/mousecurve_*.deb
```

Debian's own Rust is too old, hence rustup. To remove it: `sudo apt remove mousecurve`.

</details>

<details>
<summary>Fedora (experimental)</summary>


Needs Fedora 42 or newer. SELinux may stop the program from loading; if `mousecurvectl status` says no mouse is attached, look for `avc: denied` in `journalctl -b`.

```sh
sudo dnf install cargo rust clang pkgconf-pkg-config libbpf-devel elfutils-libelf-devel zlib-ng-compat-devel systemd-devel gtk4-devel libadwaita-devel rpm-build
cargo install cargo-generate-rpm

git clone https://github.com/greiner-petter/mousecurve.git
cd mousecurve
cargo build --release && cargo generate-rpm -p gui
sudo dnf install ./target/generate-rpm/mousecurve-*.rpm
```

To remove it: `sudo dnf remove mousecurve`.

</details>

### After installing

Mice that are already plugged in get the curve right away. Log out and back in once, so your session also re-applies the curve whenever the settings file changes. If several people use the computer, restart it once, so the curve follows whoever is using it.

Turn off your desktop's own pointer acceleration (a flat profile), or the two stack up. On GNOME, the app offers to do it for you.

## Use

Open **mousecurve** from your app menu. Changes apply as you make them, and the graph shows your mouse's current speed on the curve.

`mousecurvectl` does the same from a terminal:

| Command | What it does |
| --- | --- |
| `mousecurvectl status` | Show whether acceleration is on, the profile in use, which mice have it, and why a mouse does not work |
| `mousecurvectl on`, `off`, `toggle` | Switch acceleration; mice keep moving either way |
| `mousecurvectl enable <id>`, `disable <id>` | Switch one mouse, by the ID that `status` shows |
| `mousecurvectl profile [name]` | List your profiles, or switch every mouse to one |
| `mousecurvectl apply` | Apply the settings file to every mouse |
| `mousecurvectl import <file>` | Add and use the profiles from a Raw Accel or YeetMouse settings file |
| `mousecurvectl watch --format waybar` | Print the state whenever it changes, for status bars (`text`, `json` or `waybar`) |

## Settings

Your settings live in `~/.config/mousecurve`. The app writes them, but they are meant to be readable and editable by hand, and changes apply when you save. They are created with a flat curve, which changes nothing until you edit it. The app writes only what differs from the defaults.

`config.toml` holds what belongs to this computer:

```toml
version = 1
profile = "Gaming"

[[mouse]]
id = "046d:c094"
name = "Logitech G Pro X Superlight"
dpi = 1600
```

Every file in `profiles` is one profile, named after its file. This is `profiles/Gaming.toml`:

```toml
sensitivity = 1.2

[curve]
type = "synchronous"
sync_speed = 8.0
```

To share a profile, send its file. To add one, put its file into `profiles`, then switch to it from the title bar of the app or with `mousecurvectl profile Gaming`. One profile is in use for all mice, `Default` unless you choose another.

A misspelled or unknown setting is an error that names the file and line, rather than being ignored. `mousecurvectl status` shows it, and so does the app.

## How it works

1. When a mouse appears, udev runs `mousecurve-engine` as root. It reads the mouse's report layout and loads a HID-BPF program for that mouse. All mice share one sensitivity table, kept in kernel memory under `/sys/fs/bpf/mousecurve` and readable and writable only by the user at the computer, so a new mouse has the curve as soon as it connects. If a mouse fails, the reason is kept in `/run/mousecurve` until it works or is unplugged.
2. When you log in or connect a mouse, `mousecurve.service` runs `mousecurvectl apply --notify`. It turns your settings into that table, checked and computed outside the kernel. Each mouse's own settings (on or off, DPI and polling rate) go into a second, small table, by the mouse's USB ID.
3. For every report, the kernel program measures the speed, looks up the sensitivity and rewrites the movement. It is integer math only and costs well under a microsecond per report.
4. Saving settings re-applies them through `mousecurve.path`. When another user takes over the computer, `mousecurve-seat.path` hands the tables to them and applies their curve.

## Troubleshooting

- `mousecurvectl status` says what is wrong: no HID-BPF in the kernel, no mouse attached, a mouse that failed and why, or a problem with the settings file.
- You also get a notification when you connect a mouse, when you switch acceleration, a mouse or the profile, and when a problem appears or is solved. It shows what the engine does, not only what the settings say. Editing a curve, logging in and unplugging a mouse stay quiet.
- If a mouse is missing or failed, reconnect it, or attach every mouse from scratch and read the output:

  ```sh
  sudo /usr/lib/udev/mousecurve-engine attach-all
  ```

## License

MIT. [LICENSE](LICENSE) includes a third-party notice.
