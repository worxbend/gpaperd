# gpaperd quickstart

Get a rotating light and dark wallpaper running in about ten minutes.

When you finish, GNOME shows a new image from your folders every 15
minutes, and switches between your light and dark sets when you change
the appearance in Settings.

For every option and edge case, see the [user guide](USER_GUIDE.md) and
the man pages (`man gpaperd`, `man gpaperctl`, `man 5 gpaperd.toml`).

## Before you start

Check these four things in a terminal:

1. You are in a GNOME session:

   ```sh
   echo "$XDG_CURRENT_DESKTOP"     # must contain GNOME
   ```

2. The glycin image loaders, version 2.x, are installed. gpaperd checks
   every image with them, and refuses all images without them:

   ```sh
   ls /usr/share/glycin-loaders/2+/conf.d/   # must list .conf files
   ```

   `2+` is the literal folder name. It comes with glycin-loaders 2.x, which
   GNOME 49 and newer distributions ship. If the folder is missing, install
   your distribution's glycin loaders package (`glycin-loaders` on most
   distributions, `glycin` on Arch).

   If only `0+` or `1+` exists, your loaders are too old, and gpaperd
   refuses every image. Ubuntu 24.04 and Debian 13 ship such loaders, so
   they are not supported.

3. bubblewrap is installed, because the loaders run inside it:

   ```sh
   command -v bwrap                # must print a path
   ```

4. Your glibc is 2.39 or newer, for the prebuilt binaries:

   ```sh
   ldd --version | head -1
   ```

   On an older system, build from source instead
   ([user guide, section 2.3](USER_GUIDE.md#23-from-source)).

## Step 1: Install

Download the install script, read it, then run it:

```sh
curl -fsSLO https://raw.githubusercontent.com/worxbend/gpaperd/main/scripts/install.sh
less install.sh
sh install.sh
```

You need gpaperd 0.2.0 or newer for `set`, `ban`, `unban`, `favorite`,
`on_change`, `favorites_dir`, intervals over 1h and the Settings tile. The
script prints the version it installed.

The script needs no root. It:

- installs `gpaperd` and `gpaperctl` into `~/.local/bin`;
- writes a starter config to `~/.config/gpaperd/config.toml`;
- creates `~/Pictures/Wallpapers/light` and `~/Pictures/Wallpapers/dark`;
- starts gpaperd and makes it start at every login.

If the script warns that `~/.local/bin` is not in your `PATH`, add this
line to your login profile, then log out and back in:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

The login profile is `~/.bash_profile` if that file exists, else
`~/.profile` for bash, or `~/.zprofile` for zsh. Keyboard shortcuts that
GNOME starts may not see `~/.local/bin` even when the script gave no
warning. Editing the login profile does not help `on_change`: gpaperd runs
it under systemd, whose `PATH` usually lacks `~/.local/bin`. Give its
program as a `~/` or absolute path, as in Step 5.

## Step 2: Add your images

Copy at least two images into each folder:

```sh
cp ~/Downloads/day-*.jpg   ~/Pictures/Wallpapers/light/
cp ~/Downloads/night-*.jpg ~/Pictures/Wallpapers/dark/
```

gpaperd picks up new, removed and renamed files at once. You do not need
to restart it. It takes files with these extensions: jpg, jpeg, png, webp,
jxl, avif, heic, heif, tif, tiff, bmp, gif and qoi. It skips SVG files
without a message, and that includes GNOME's own backgrounds.

Only have one set of images? Use the same folder for both styles
(see Step 5).

## Step 3: Check that it runs

```sh
gpaperctl status
```

It shows which image each style has and when the next change comes. If it
says gpaperd is not running, see [Fix a problem](#fix-a-problem).

Now try it:

```sh
gpaperctl next
```

Your wallpaper changes at once. If it says `no other light image to show`,
that folder has fewer than two images.

Open **Settings → Appearance** and switch the style between **Default**
(light) and **Dark**. GNOME shows the image from the matching folder.

## Step 4: Check your config

The starter config is short:

```toml
# gpaperd config. Every key: man 5 gpaperd.toml, or config.example.toml here.
# Edits apply while gpaperd runs; `gpaperd check-config` validates this file.

[general]
interval = "15m"        # range: man 5 gpaperd.toml
order = "random"        # or "alphabetical"

[light]
sources = ["~/Pictures/Wallpapers/light"]

[dark]
sources = ["~/Pictures/Wallpapers/dark"]
```

`interval` takes `1m` to `7d` with gpaperd 0.2.0 or newer.

Edit `~/.config/gpaperd/config.toml` with any editor. gpaperd applies a
saved edit while it runs. To check a file for mistakes:

```sh
gpaperd check-config
```

It prints how many images each source has, or the line and column of an
error. If an edit has an error, gpaperd keeps running with the last good
config.

## Step 5: Make it yours

Each snippet works on its own, and shows the table its keys belong to. Put
the keys under the header that is already in your config, and change a line
that is already there. Do not add a second `[general]`, `[light]` or
`[dark]` header: gpaperd refuses a file with a duplicate table.

Change the wallpaper once a day:

```toml
[general]
interval = "1d"
```

The deadline survives restarts and reboots.

Use one folder for both light and dark:

```toml
[light]
sources = [{ dir = "~/Pictures/Wallpapers", recursive = true }]

[dark]
sources = [{ dir = "~/Pictures/Wallpapers", recursive = true }]
```

`recursive = true` makes it find the images in `light/` and `dark/` too.
Without it, gpaperd reads only the files directly in `~/Pictures/Wallpapers`.

Use different timing for day and night:

```toml
[light]
interval = "10m"
sources = ["~/Pictures/Wallpapers/light"]

[dark]
interval = "1h"
sources = ["~/Pictures/Wallpapers/dark"]
```

Add an image from the web. gpaperd downloads it once and keeps a copy for
offline use:

```toml
[light]
sources = [
  "~/Pictures/Wallpapers/light",
  "https://example.com/wallpapers/dawn.jpg",
]
```

Keep a folder of favorites, filled by `gpaperctl favorite`:

```toml
[general]
favorites_dir = "~/Pictures/Favorites"
```

Run a command each time the wallpaper changes, for example to update a
color theme. It runs without a shell, and `GPAPERD_PATH` holds the image.
Give the program as a `~/` or absolute path:

```toml
[general]
on_change = ["~/bin/wallpaper-changed"]
```

All settings are in the
[user guide, section 4](USER_GUIDE.md#4-configure) and in
`~/.config/gpaperd/config.example.toml`.

## Everyday commands

```sh
gpaperctl next                 # show the next image now
gpaperctl previous             # go back one image
gpaperctl set --style light ~/Pictures/Wallpapers/light/lake.jpg   # show this image now
gpaperctl ban                  # never show this image again
gpaperctl favorite             # copy this image into favorites_dir
gpaperctl pause                # stop changing
gpaperctl resume               # start changing again
gpaperctl status               # what is shown, and when it changes next
gpaperctl restore              # put your old wallpaper back and pause
```

`next`, `previous`, `set`, `ban`, `favorite`, `pause` and `resume` act on
the style on screen. Add `--style light`, `--style dark` or `--style both`
to pick another. `status` and `restore` always cover both styles.

`gpaperctl set` only takes images that are already in that style's
sources. With `--style both`, the image must be in both styles' sources.

`gpaperctl ban` never deletes the file. To bring it back, run
`gpaperctl unban` with the path exactly as `gpaperctl status` lists it.
If two banned URLs differ only in the parts that status hides, such as a
password or a query, give the full URL from the config.

### Add a keyboard shortcut

To skip an image with a key:

1. Print the full path of gpaperctl. Shortcuts do not use your terminal's
   `PATH`, so the command needs it:

   ```sh
   echo ~/.local/bin/gpaperctl
   ```

2. Open **Settings → Keyboard → View and Customize Shortcuts → Custom
   Shortcuts**, and add a shortcut.
3. Name it `Next wallpaper`. Set the command to the path from step 1 plus
   ` next`, such as `/home/you/.local/bin/gpaperctl next`.
4. Click **Set Shortcut…**, press the keys you want to use, then click
   **Add**.

### When you pick a wallpaper in Settings

If you choose another wallpaper in **Settings → Appearance**, gpaperd
pauses so it does not undo your choice. To go back to rotating, run
`gpaperctl resume`.

You can also pick gpaperd's tile in the same Settings page. Tiles have no
captions: gpaperd's tile shows your current images, and is usually the
last one. With `apply_mode = "uri"` there is no tile; use
`gpaperctl resume` then.

## Fix a problem

| Problem | What to do |
| --- | --- |
| `gpaperctl: command not found` | Add `~/.local/bin` to your `PATH` (Step 1) |
| gpaperctl says gpaperd is not running | Run `journalctl --user -u gpaperd -n 50` and read the last lines |
| The unit failed with status 78 | Your config has an error: run `gpaperd check-config`, fix it, then `systemctl --user restart gpaperd` |
| No image is ever shown | The glycin loaders or bubblewrap are missing (see [Before you start](#before-you-start)). Install them, then `systemctl --user restart gpaperd` |
| Loaders are installed, but every image is refused | Only `0+` or `1+` exists under `/usr/share/glycin-loaders/`: your distribution's loaders are too old (see [Before you start](#before-you-start)) |
| `gpaperctl next` says `no other light image to show` | Put at least two images into that style's folder |
| Status changes but the screen does not | Add `apply_mode = "uri"` under the existing `[general]` header. There is no Settings tile in this mode |
| Status says `paused: external change` | Something else set the wallpaper. Run `gpaperctl resume` |

More cases are in the
[user guide, section 8](USER_GUIDE.md#8-troubleshooting).

## Undo or remove

Put your old wallpaper back at any time:

```sh
gpaperctl restore
```

`restore` writes back the wallpaper you had before you installed gpaperd,
even if you picked another one in Settings since then. To go back to
rotating after that, run `gpaperctl resume`.

To uninstall, run the same install script with `--uninstall`. If gpaperd
is running, it restores your wallpaper first. Then it removes gpaperd and
keeps your config and state. To keep a wallpaper you picked in Settings,
stop gpaperd first with `systemctl --user stop gpaperd`: the script then
does not restore.

```sh
sh install.sh --uninstall
```

If you installed with `--prefix`, the script finds the install from the
gpaperd unit.

A later reinstall keeps the saved state, so after a restore gpaperd starts
paused. Run `gpaperctl resume --style both` to start rotating again.

To also delete your config, saved state, downloaded images, and the copies
of your images that GNOME shows, run this instead:

```sh
sh install.sh --uninstall --purge
```

If gpaperd is not running when you purge, nothing restores your wallpaper
and GNOME may show none. Pick a wallpaper in **Settings → Appearance** then.
