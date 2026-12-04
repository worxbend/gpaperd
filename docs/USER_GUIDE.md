# gpaperd user guide

gpaperd changes your GNOME wallpaper on a timer. It keeps one set of images
for the light style and one for the dark style, and GNOME shows whichever
matches your appearance setting. `gpaperctl` controls the running daemon.

This guide covers installing, starting, configuring and removing gpaperd.
For the short path from nothing to a rotating wallpaper, read the
[quickstart](QUICKSTART.md) first.
The full reference is in the man pages: `man gpaperd`, `man gpaperctl` and
`man 5 gpaperd.toml`.

## 1. Requirements

- Linux, x86_64 or aarch64, with a GNOME 49 or newer session.
- systemd as the user session manager. GNOME on almost every distribution
  uses it.
- GLib, libseccomp and fontconfig. A GNOME desktop already has them.
- Required: `glycin-loaders` 2.x and `bubblewrap` (`bwrap`). With them,
  gpaperd checks each image with the same sandboxed decoders gnome-shell
  uses. Without them no image passes its check: the log warns
  `glycin cannot decode in its sandbox` and status shows
  `file is incomplete`. Later checks try the sandbox again, but an image
  already checked 4 times waits for its file to change. After installing
  them, `systemctl --user restart gpaperd` checks every image again.
- The loaders must be version 2.x, which GNOME 49 and newer distributions
  ship. `ls /usr/share/glycin-loaders/2+/conf.d/` must list `.conf` files;
  `2+` is the literal folder name. If only `0+` or `1+` exists, the loaders
  are too old and every image is refused. Ubuntu 24.04 and Debian 13 ship
  such loaders, so they are not supported.

The release binaries are built on Ubuntu 24.04 and need glibc 2.39 or newer.
That is about glibc only: Ubuntu 24.04's own loaders are too old. On a
system with an older glibc, build from source (section 2.3).

## 2. Install

This guide needs gpaperd 0.2.0 or newer. Older releases lack `set`, `ban`,
`unban`, `favorite`, `on_change`, `favorites_dir`, intervals over 1h and
the Settings tile, and a config that uses them stops an older gpaperd
from starting.
`gpaperd --version` prints the version.

### 2.1 Install script (recommended)

Save the script and read it, then run it:

```sh
curl -fsSLO https://raw.githubusercontent.com/worxbend/gpaperd/main/scripts/install.sh
less install.sh
sh install.sh
```

The script:

1. downloads the newest release for your CPU from GitHub and checks it
   against the release's `SHA256SUMS`;
2. installs `gpaperd` and `gpaperctl` into `~/.local/bin`, the man pages into
   `~/.local/share/man`, and the user unit into
   `~/.config/systemd/user/gpaperd.service`;
3. writes a starter config to `~/.config/gpaperd/config.toml` if you have
   none, creates `~/Pictures/Wallpapers/light` and `~/Pictures/Wallpapers/dark`,
   and puts the fully commented `config.example.toml` next to it;
4. warns about missing libraries, loaders or a `~/.local/bin` missing from
   your `PATH`;
5. in a GNOME session, enables and starts the unit. Outside GNOME it only
   installs the unit.

It needs no root and touches nothing outside your home directory.

Options, on the script you just read:

```sh
sh install.sh --help
sh install.sh --version v0.2.0   # a given release
sh install.sh --no-start         # install, do not start
sh install.sh --start            # start even from a shell outside GNOME, such as SSH
sh install.sh --prefix ~/apps    # binaries in ~/apps/bin
```

With `--start`, systemd still skips the unit unless the session's
`XDG_CURRENT_DESKTOP` includes `GNOME`. The script warns when systemd
skips it.

### 2.2 cargo binstall

If you use [cargo-binstall](https://github.com/cargo-bins/cargo-binstall),
it downloads the same release archives:

```sh
cargo binstall --git https://github.com/worxbend/gpaperd gpaperd-daemon gpaperd-ctl
```

The binaries land in `~/.cargo/bin`. binstall installs no unit, man pages or
config: follow section 3 with the files from the repository's `dist/`
folder.

### 2.3 From source

Install a Rust toolchain (edition 2024) and the development packages. On
Debian or Ubuntu:

```sh
sudo apt install pkg-config libglib2.0-dev libseccomp-dev libfontconfig-dev
```

Then:

```sh
git clone https://github.com/worxbend/gpaperd
cd gpaperd
cargo install --path crates/daemon --locked   # gpaperd
cargo install --path crates/ctl --locked      # gpaperctl
```

The binaries land in `~/.cargo/bin`, which is where `dist/gpaperd.service`
looks. Continue with section 3.

## 3. Start

The install script does this for you in a GNOME session. By hand:

```sh
install -Dm644 dist/gpaperd.service ~/.config/systemd/user/gpaperd.service
systemctl --user daemon-reload
systemctl --user enable --now gpaperd.service
```

`enable` makes it start with every GNOME login; `--now` starts it at once.
The unit belongs to the graphical session, so it stops when you log out.
Outside GNOME it skips itself.

Check that it runs:

```sh
gpaperctl status
systemctl --user status gpaperd
journalctl --user -u gpaperd -f
```

The first time it runs, gpaperd saves your current wallpaper settings, then
points GNOME's background keys at two files it manages in
`~/.local/share/gpaperd/slots/`. `gpaperctl restore` puts your old settings
back at any time, even over a wallpaper picked in Settings later. A key an administrator locked stays as it is: restore
writes the others and fails, naming the locked keys.

If the state file is lost, gpaperd does not save keys that name a slot or a
downloaded image as your settings, and `restore` fails with `no original
keys are saved`. With `apply_mode = "uri"`, a key that names one of your own
images is saved instead, and `restore` puts that image back.

## 4. Configure

The config file is `~/.config/gpaperd/config.toml`. gpaperd applies an edit
while it runs; you do not need to restart it. If an edit has an error, the
running config stays and the journal shows the line and column. To check a
file yourself:

```sh
gpaperd check-config
```

It prints how many images each source has and exits non-zero on errors, so
it also works in a dotfiles CI job.

### 4.1 A minimal config

```toml
[general]
interval = "15m"        # how often the wallpaper changes: 1m to 7d
order = "random"        # or "alphabetical"

[light]
sources = ["~/Pictures/Wallpapers/light"]

[dark]
sources = ["~/Pictures/Wallpapers/dark"]
```

Drop images into those folders. New, removed and renamed files are picked up
at once. Supported formats: JPEG, PNG, WebP, JPEG XL, AVIF, HEIC/HEIF, TIFF,
BMP, GIF and QOI (JPEG XL and HEIC need the matching glycin loader).
SVG is not supported: an `.svg` file, GNOME's own backgrounds included, is
skipped without a warning.
A file whose name is not valid UTF-8 is skipped with the scan warning
`file name is not UTF-8`.

### 4.2 Sources

Each style takes a list of sources. Mix them freely:

```toml
[light]
sources = [
  "~/Pictures/Wallpapers/light",                         # a folder (or a file)
  { dir = "~/Pictures/Wallpapers/shared", recursive = true },
  { file = "~/Pictures/hero.jxl" },
  "https://example.com/wallpapers/dawn.jpg",             # downloaded and cached
]
```

- `~`, `$VAR` and `${VAR}` are expanded. Relative paths are relative to the
  config file, so a config kept in a dotfiles repository works.
- A folder that does not exist yet is fine; gpaperd waits for it.
- Folders on NFS, SMB or FUSE are polled every 5 minutes. Set
  `{ dir = "...", poll = "1m" }` for another period.
- Downloaded images are kept in `~/.cache/gpaperd/remote` and shown even when
  you are offline.
- A URL whose host is a loopback, unspecified (`0.0.0.0`, `[::]`),
  private or link-local IP address is not fetched and not retried; use a
  host name.
  A redirect to such an address, or from https to http, is not followed.
- A URL refused that way, or answered with 401, 403, a non-image or an
  oversized body, keeps its cached copy. With nothing cached it counts as
  gone, so with `empty_style = "use-other-style"` the style rotates through
  the other style's images.
- `gpaperd check-config` shows why a URL failed, such as
  `remote, not cached (last error: HTTP 404 Not Found)` or
  `remote, not fetched: private address`.
- The same folder can appear in both styles.

### 4.3 Common settings

All keys go under `[general]`. `interval` and `order` can also be set per
style under `[light]` or `[dark]`.

| Key | Default | What it does |
| --- | --- | --- |
| `interval` | `"15m"` | Time between changes, `1m` to `7d` (`"1d"` for daily, `"7d"` for weekly). Counts only time the style is on screen when `rotate_hidden` is false. The deadline is saved: after a restart or reboot gpaperd changes the wallpaper soon if it is overdue, else waits the time left; after suspend it changes it on resume if it fell due |
| `order` | `"random"` | `random` shows every image once per round; `alphabetical` follows file names |
| `picture_options` | not set | `zoom`, `scaled`, `centered`, `stretched`, `wallpaper` or `spanned`. Unset leaves GNOME's value, but `none` becomes `zoom` |
| `rotate_hidden` | `false` | Also rotate the style that is not on screen |
| `empty_style` | `"use-other-style"` | A style without images rotates through the other style's images, on its own interval; `keep-current` leaves its image |
| `on_external_change` | `"pause"` | When you pick a wallpaper in Settings: `pause` gpaperd, or put its own back (`reassert-next-tick`, `reassert-now`) |
| `pause_when_locked` | `false` | Stop the timers while the screen is locked |
| `remote_refresh` | `"startup"` | Check downloaded images for a new version: `startup`, a period of 1 h or more, or `never` |
| `link` | `true` | Hardlink images into the slot when possible; `false` always copies |
| `apply_mode` | `"slots"` | `uri` writes each image's own path to GNOME instead of using slot files |
| `max_pixels` | `100_000_000` | Skip images larger than this (width × height) |
| `favorites_dir` | not set | Folder that `gpaperctl favorite` copies into, such as `"~/Pictures/Favorites"`. Created when missing |
| `on_change` | not set | A command to run when the image changes, such as `["notify-send", "Wallpaper changed"]`. See 4.5 |

`~/.config/gpaperd/config.example.toml` shows every key with comments.

### 4.4 Examples

Change every 5 minutes in daylight, every 30 at night, both in file-name
order:

```toml
[general]
order = "alphabetical"

[light]
interval = "5m"
sources = ["~/Pictures/Wallpapers/day"]

[dark]
interval = "30m"
sources = ["~/Pictures/Wallpapers/night"]
```

One folder for both styles, and keep gpaperd's choice even when another
tool changes the wallpaper:

```toml
[general]
on_external_change = "reassert-next-tick"

[light]
sources = ["~/Pictures/Wallpapers"]

[dark]
sources = ["~/Pictures/Wallpapers"]
```

### 4.5 Run a command when the wallpaper changes

`on_change` names a program and its arguments. gpaperd runs it, with no
shell, each time a style shows another image and each time GNOME switches
between light and dark:

```toml
[general]
on_change = ["~/bin/wallpaper-changed"]
```

The program gets these variables:

- `GPAPERD_EVENT`: `changed`, or `switched` for a light/dark switch.
- `GPAPERD_STYLE`: `light` or `dark`.
- `GPAPERD_ID`: the image's id, as `gpaperctl status` shows it (URL
  credentials and query removed).
- `GPAPERD_PATH`: the image file itself, or the downloaded copy of a URL.
- `GPAPERD_VISIBLE`: `1` when that style is on screen, `0` when it is the
  other one.

A minimal script:

```sh
#!/bin/sh
[ "$GPAPERD_VISIBLE" = 1 ] || exit 0
notify-send "New wallpaper" "$GPAPERD_PATH"
```

- A bare name like `notify-send` is looked up in the `PATH` of the systemd
  user manager (`systemctl --user show-environment`), not your shell's.
  That `PATH` usually lacks `~/.local/bin` and `~/bin`, so give a program
  from there as a `~/` path. A path must be absolute or start with `~/`.
  Only the program gets `~` expanded. `gpaperd check-config` warns when a
  program given as a path is missing or not executable.
- No shell runs: `|`, `>` and `$VAR` in the arguments are passed as they
  are. Use `["sh", "-c", "…"]` if you want a shell.
- gpaperd does not wait for the command. Its output goes to the journal
  (`journalctl --user -u gpaperd`), and so does a failure.
- It does not run when gpaperd starts and the wallpaper is still the one
  from last time.
- Stopping or restarting gpaperd ends commands still running: systemd
  stops them with the unit, and each is logged as `on_change failed` with
  signal 15. Start a long job with `systemd-run --user` so it runs on its
  own.

## 5. Everyday use

```sh
gpaperctl next                 # next image now, for the style on screen
gpaperctl next --style both    # both styles
gpaperctl previous             # back to the image before (20 kept per style)
gpaperctl set --style light ~/Pictures/Wallpapers/light/lake.jpg   # show this one now
gpaperctl ban                  # never show this image again; show the next
gpaperctl unban /home/me/Pictures/Wallpapers/grey.jpg   # undo a ban
gpaperctl favorite             # copy this image into favorites_dir
gpaperctl pause                # stop changing; resume continues
gpaperctl resume
gpaperctl status               # what is shown, when it changes next
gpaperctl status --json
gpaperctl reload               # apply the config now and show any error
gpaperctl refresh              # check downloaded images for new versions
gpaperctl restore              # put your original wallpaper back and pause
```

`--style` takes `light`, `dark`, `visible` (the default) or `both`.
`next` needs another image to go to: with one light image, it says
`no other light image to show`.

A bare `gpaperctl resume` ends the pause of the style on screen. It also
ends the other style's pause when `gpaperctl restore` or another tool, such
as Settings, caused it. A style you paused yourself with
`gpaperctl pause --style light` stays paused until you resume that style.
A later `gpaperctl restore` replaces that pause: a bare `gpaperctl resume`
then resumes both styles.

`gpaperctl set` takes a file from the style's sources, or a URL as the
config lists it or as `gpaperctl status` prints it. A file elsewhere is refused and nothing changes: add
its folder to `sources` first. With `--style both`, the image must be in
both styles' sources. The image gets a full interval, a pause stays on,
and `gpaperctl previous` brings back the image before it.

`gpaperctl ban` is for an image you never want to see again. gpaperd shows
the next one at once and skips the banned one from then on, in both styles,
also after a restart. The file stays where it is. `gpaperctl status` lists
banned images; `gpaperctl unban` with a path from that list brings one
back. If two banned URLs differ only in the password or query that status
hides, give the full URL from the config. If you ban a style's last image, it rotates through the other
style's images, or with `empty_style = "keep-current"` keeps the banned one
until you add images. While a style borrows that way, `gpaperctl ban` bans
the other style's image it shows.

`gpaperctl favorite` copies the image on screen into `favorites_dir`. Set
that key first; without it the command says so. A downloaded image is
named after the end of its URL. When that name has no extension, it gets
the extension of the downloaded format: a JPEG from
`https://example.com/1920/1080` becomes `1080.jpg`. An existing file is
never overwritten: a second copy of `lake.jpg` becomes `lake-1.jpg`.

If you choose a wallpaper in GNOME Settings, Settings sets it for both
styles, so gpaperd pauses both (with the default
`on_external_change = "pause"`). `gpaperctl resume` or a config reload
writes gpaperd's images back for both. The pause also ends when the keys
point at gpaperd again.

In the default `apply_mode = "slots"`, Settings lists gpaperd's tile among
its wallpapers. Tiles have no captions: gpaperd's tile shows your current
images and is usually the last one. In Settings, the **Default** style
button is the light style. Picking the tile points both keys at gpaperd's
slot files again, which ends the pause, and sets the picture options to
`picture_options` (or `zoom` when unset). gpaperd writes the tile at start
and when a config reload changes `apply_mode` or `picture_options`; with
`apply_mode = "uri"` it removes it, so use `gpaperctl resume` then. After
`gpaperctl restore`, picking the tile shows gpaperd's images but rotation
stays paused until `gpaperctl resume`.

An open Settings window keeps the preview it drew. Close and reopen
Settings to see the current images: gpaperd deletes GNOME's cached
previews of a slot each time it changes it.

## 6. Update

Save and read the current script again, as in section 2.1, then run it.
It replaces the binaries, keeps your config, and restarts gpaperd if it was
running:

```sh
sh install.sh
```

With `--no-start`, the old version keeps running until
`systemctl --user restart gpaperd`.

With binstall or from source, reinstall the same way, then
`systemctl --user restart gpaperd`.

Going back to a release older than 0.2.0, for example with `--version`,
drops your bans: the older gpaperd rewrites the state file without them.

## 7. Uninstall

Save and read the script as in section 2.1, then:

```sh
sh install.sh --uninstall
```

If gpaperd is running, this first puts your original wallpaper back
(`gpaperctl restore`). That is the wallpaper from before you installed
gpaperd, even if you picked another one in Settings since then. To keep
that pick, stop gpaperd first with `systemctl --user stop gpaperd`: the
script then does not restore. Then it stops and disables the unit, and removes the
binaries, man pages, unit and gpaperd's tile in Settings. If you installed
with `--prefix`, the script finds the binaries from the unit, so you need
not repeat it.

Your config and state stay. A later reinstall reads that state, so after a
restore gpaperd starts paused; run `gpaperctl resume --style both` to rotate again. The
install script prints this hint too.

To remove the config and state too, along with the slot files that GNOME
shows and the download cache, run this instead:

```sh
sh install.sh --uninstall --purge
```

When gpaperd is running, `--purge` stops with an error if
`gpaperctl restore` fails: the slot files it would delete are what GNOME
shows, and the state file holds your original wallpaper keys. Stop gpaperd
first to purge without restoring. When gpaperd is not running, `--purge`
goes on, and warns if GNOME still points at the slot files it deletes.
Pick a wallpaper in Settings then.

By hand:

```sh
gpaperctl restore
systemctl --user disable --now gpaperd.service
rm ~/.config/systemd/user/gpaperd.service \
    ~/.local/bin/gpaperd ~/.local/bin/gpaperctl \
    ~/.local/share/man/man1/gpaperd.1 \
    ~/.local/share/man/man1/gpaperctl.1 \
    ~/.local/share/man/man5/gpaperd.toml.5 \
    ~/.local/share/gnome-background-properties/gpaperd.xml
systemctl --user daemon-reload
```

## 8. Troubleshooting

| Symptom | What to do |
| --- | --- |
| `gpaperctl` says gpaperd is not running | `systemctl --user status gpaperd`, then `journalctl --user -u gpaperd` |
| The unit is skipped ("condition failed") | Not a GNOME session: `XDG_CURRENT_DESKTOP` does not contain `GNOME` |
| The unit failed with status 78 | The config has an error or is not valid UTF-8: `gpaperd check-config` shows the error. Fix it, then `systemctl --user restart gpaperd` |
| The unit failed with status 69 | GNOME's background settings are missing: not a GNOME session |
| Status says `paused: external change` | Something else set the wallpaper. `gpaperctl resume` or a config reload |
| Both styles say `paused: by user` after a reinstall | The last uninstall restored your wallpaper. `gpaperctl resume --style both` |
| Status shows changes but the screen does not change | Your GNOME release does not reload slot files. Set `apply_mode = "uri"` |
| Some images are never shown | `gpaperctl status --json` lists bad images with the reason (command below). HEIC and JPEG XL need glycin loaders |
| Every image is refused although the loaders are installed | Only `0+` or `1+` exists under `/usr/share/glycin-loaders/`: the loaders are too old (section 1) |
| A URL is never shown | `gpaperd check-config` prints its last error |
| The journal says `on_change did not start` | The program was not found or cannot run; the line names it and the reason. Give it as a `~/` or absolute path to an executable file (section 4.5) |
| A network folder updates late | It is polled; set `poll = "1m"` on that source |
| `gpaperctl: command not found` | Add `~/.local/bin` to your `PATH` |

To list the bad images with their reasons:

```sh
gpaperctl status --json | jq -r '.styles[].bad[] | "\(.id): \(.reason)"'
```

More cases are in the README's Troubleshooting section and in `man gpaperd`.

## Known limits

gpaperd 0.1 has not yet been tested on a live GNOME 50 or 51 session. If
the wallpaper does not change while `gpaperctl status` shows new images, set
`apply_mode = "uri"` and please open an issue at
<https://github.com/worxbend/gpaperd/issues>.
