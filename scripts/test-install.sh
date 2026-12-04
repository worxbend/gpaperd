#!/bin/sh
# Tests scripts/install.sh against a local fake release.
#
#   sh scripts/test-install.sh
#
# Each case gets its own temp HOME and XDG dirs, and stub systemctl and
# gsettings come first on PATH, so nothing reaches the real user manager,
# dconf or home. INSTALLER=path tests another copy of the script.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
installer=${INSTALLER:-$here/install.sh}
dist=$here/../dist
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
# A trapped signal would only run the cleanup and go on with the next case.
trap 'exit 130' INT
trap 'exit 143' TERM
failures=0
case_no=0
current=

fail() {
    printf 'FAIL [%s]: %s\n' "$current" "$1" >&2
    failures=$((failures + 1))
}

# check DESCRIPTION COMMAND...: one assertion; a failure does not stop the run.
check() {
    what=$1
    shift
    "$@" || fail "$what"
}

has_text() { grep -qF -- "$2" "$1"; }
lacks_text() { ! grep -qF -- "$2" "$1"; }
not() { ! "$@"; }

write_stub() {
    cat > "$1"
    chmod 755 "$1"
}

# Fresh home, XDG dirs and stubs. Sets $case_dir, $out, $err, $log.
fresh() {
    current=$1
    case_no=$((case_no + 1))
    case_dir=$root/case$case_no
    stubs=$case_dir/stubs
    mkdir -p "$stubs" "$case_dir/home" "$case_dir/sys" "$case_dir/run"
    chmod 700 "$case_dir/run"
    out=$case_dir/out
    err=$case_dir/err
    log=$case_dir/log
    : > "$log"
    export HOME="$case_dir/home"
    export XDG_CONFIG_HOME="$HOME/.config" XDG_DATA_HOME="$HOME/.local/share"
    export XDG_STATE_HOME="$HOME/.local/state" XDG_CACHE_HOME="$HOME/.cache"
    export XDG_DATA_DIRS="$case_dir/sys" XDG_RUNTIME_DIR="$case_dir/run"
    export GSETTINGS_BACKEND=keyfile DBUS_SESSION_BUS_ADDRESS="unix:path=$case_dir/run/none"
    export PATH="$stubs:$base_path" STUB_LOG="$log"
    unset XDG_CURRENT_DESKTOP STUB_ACTIVE STUB_DESKTOP STUB_STATUS STUB_URI STUB_GPAPERD_RC
    write_stub "$stubs/systemctl" <<'EOF'
#!/bin/sh
printf 'systemctl %s\n' "$*" >> "$STUB_LOG"
case "$*" in
*show-environment*) printf 'XDG_CURRENT_DESKTOP=%s\n' "${STUB_DESKTOP:-}" ;;
*is-active*) exit "${STUB_ACTIVE:-3}" ;;
esac
exit 0
EOF
    write_stub "$stubs/gsettings" <<'EOF'
#!/bin/sh
printf "'%s'\n" "${STUB_URI:-file:///usr/share/backgrounds/stock.jxl}"
EOF
}

run_installer() {
    if sh "$installer" "$@" > "$out" 2> "$err"; then rc=0; else rc=$?; fi
}

# Sources the installer's functions in a subshell and runs "$@" there.
lib() (
    GPAPERD_INSTALL_LIB=1
    # shellcheck source=scripts/install.sh
    . "$installer"
    "$@"
)

# --- a fake release ----------------------------------------------------------

base_path=$PATH
case "$(uname -m)" in
x86_64 | amd64) arch=x86_64 ;;
aarch64 | arm64) arch=aarch64 ;;
*) arch=$(uname -m) ;;
esac
tag=v9.9.9
name=gpaperd-$tag-$arch-linux-gnu
release=$root/release
pkg=$root/pkg/$name
mkdir -p "$release" "$pkg/dist/man"
cp "$dist/gpaperd.service" "$dist/config.example.toml" "$pkg/dist/"
cp "$dist/man/gpaperd.1" "$dist/man/gpaperctl.1" "$dist/man/gpaperd.toml.5" "$pkg/dist/man/"
write_stub "$pkg/gpaperd" <<'EOF'
#!/bin/sh
if [ "${1:-}" = --version ]; then
    if [ "${STUB_GPAPERD_RC:-0}" -ne 0 ]; then
        echo "gpaperd: /lib/libc.so.6: version 'GLIBC_2.39' not found" >&2
        exit "$STUB_GPAPERD_RC"
    fi
    echo "gpaperd 9.9.9"
fi
exit 0
EOF
write_stub "$pkg/gpaperctl" <<'EOF'
#!/bin/sh
printf 'gpaperctl %s\n' "$*" >> "$STUB_LOG"
[ "${1:-}" != status ] || printf '%s\n' "${STUB_STATUS:-light: a.jpg}"
exit 0
EOF
tar -C "$root/pkg" -czf "$release/$name.tar.gz" "$name"
(cd "$release" && sha256sum "$name.tar.gz" > SHA256SUMS)
export GPAPERD_RELEASE_BASE="file://$release"

# --- cases -------------------------------------------------------------------

fresh "systemd_exec_word"
# The $ in these paths is literal on purpose.
# shellcheck disable=SC2016
check "a \$ stays literal" \
    [ "$(lib systemd_exec_word '/home/u/d$x/bin/gpaperd')" = '"/home/u/d$x/bin/gpaperd"' ]
check "% is doubled" [ "$(lib systemd_exec_word '/a b/c%d/gpaperd')" = '"/a b/c%%d/gpaperd"' ]
# shellcheck disable=SC2016
for path in '/a b/c%d/gpaperd' '/x\y"z$w/bin/gpaperd'; do
    check "exec path round trip: $path" \
        [ "$(lib systemd_exec_path "$(lib systemd_exec_word "$path")")" = "$path" ]
done
check "an unquoted word is not ours" lib not systemd_exec_path '%h/.cargo/bin/gpaperd'

fresh "--purge needs --uninstall"
run_installer --purge
check "exits non-zero" [ "$rc" -ne 0 ]
check "says why" has_text "$err" "--purge only works with --uninstall"
check "installed nothing" [ ! -e "$HOME/.local/bin/gpaperd" ]
for order in "--uninstall --purge" "--purge --uninstall"; do
    fresh "$order parses"
    # shellcheck disable=SC2086 # two words on purpose
    run_installer $order
    check "exits 0" [ "$rc" -eq 0 ]
done

fresh "glycin_loader_state"
sys=$case_dir/sys
check "nothing: none" [ "$(lib glycin_loader_state)" = none ]
mkdir -p "$sys/glycin-loaders/1+/conf.d"
touch "$sys/glycin-loaders/1+/conf.d/a.conf"
check "1+ only: old" [ "$(lib glycin_loader_state)" = old ]
rm -r "$sys/glycin-loaders"
mkdir -p "$sys/glycin-loaders/2+/conf.d"
check "empty 2+/conf.d: none" [ "$(lib glycin_loader_state)" = none ]
mkdir -p "$case_dir/opt/glycin-loaders/2+/conf.d"
touch "$case_dir/opt/glycin-loaders/2+/conf.d/x.conf"
check "2+ conf outside /usr: ok" [ "$(XDG_DATA_DIRS="$sys:$case_dir/opt" lib glycin_loader_state)" = ok ]

fresh "a gpaperd that cannot run"
export STUB_GPAPERD_RC=1
run_installer --version "$tag" --no-start
check "exits non-zero" [ "$rc" -ne 0 ]
check "names glibc 2.39" has_text "$err" "glibc 2.39"
check "installed no gpaperd" [ ! -e "$HOME/.local/bin/gpaperd" ]

fresh "upgrade over ssh restarts a running gpaperd"
export STUB_ACTIVE=0
run_installer --version "$tag"
check "exits 0" [ "$rc" -eq 0 ]
check "restarts the unit" has_text "$log" "restart gpaperd"
check "says restarted" has_text "$out" "restarted gpaperd"

fresh "upgrade with --no-start keeps the old daemon"
export STUB_ACTIVE=0
run_installer --version "$tag" --no-start
check "exits 0" [ "$rc" -eq 0 ]
check "no restart" lacks_text "$log" "restart"
check "says the old version runs" has_text "$out" "still running the old version"

fresh "--start outside GNOME is skipped by systemd"
export XDG_CURRENT_DESKTOP=sway STUB_DESKTOP=sway
run_installer --version "$tag" --start
check "exits 0" [ "$rc" -eq 0 ]
check "starts the unit" has_text "$log" "start gpaperd"
check "no false start message" lacks_text "$out" "started gpaperd"
check "explains the skip" has_text "$err" "skipped"

for prefix_name in apps "my apps/50%x"; do
    fresh "plain --uninstall finds --prefix $prefix_name"
    prefix=$HOME/$prefix_name
    run_installer --version "$tag" --no-start --prefix "$prefix"
    check "install exits 0" [ "$rc" -eq 0 ]
    check "binary installed" [ -x "$prefix/bin/gpaperd" ]
    run_installer --uninstall
    check "uninstall exits 0" [ "$rc" -eq 0 ]
    check "gpaperd removed" [ ! -e "$prefix/bin/gpaperd" ]
    check "gpaperctl removed" [ ! -e "$prefix/bin/gpaperctl" ]
    check "man pages removed" [ ! -e "$prefix/share/man/man1/gpaperd.1" ]
    check "restore ran" has_text "$log" "gpaperctl restore"
    check "names the resume" has_text "$out" "resume"
done

fresh "uninstall without gpaperctl warns"
# The unit is left: gpaperd may be installed under another prefix.
mkdir -p "$XDG_CONFIG_HOME/systemd/user"
: > "$XDG_CONFIG_HOME/systemd/user/gpaperd.service"
run_installer --uninstall
check "exits 0" [ "$rc" -eq 0 ]
check "warns about the skipped restore" has_text "$err" "no gpaperctl"
check "no false paused state" lacks_text "$out" "kept state is paused"

fresh "a second uninstall after a plain uninstall is quiet"
run_installer --version "$tag" --no-start
check "install exits 0" [ "$rc" -eq 0 ]
run_installer --uninstall
check "first uninstall exits 0" [ "$rc" -eq 0 ]
run_installer --uninstall --purge
check "exits 0" [ "$rc" -eq 0 ]
check "no gpaperctl warning" lacks_text "$err" "no gpaperctl"
check "no false warning" lacks_text "$err" "wallpaper not restored"

fresh "purge after a restore does not warn"
export STUB_URI="file://$HOME/.local/share/gpaperd/slots/light"
run_installer --version "$tag" --no-start
check "install exits 0" [ "$rc" -eq 0 ]
run_installer --uninstall --purge
check "exits 0" [ "$rc" -eq 0 ]
check "restore ran" has_text "$log" "gpaperctl restore"
check "no false warning" lacks_text "$err" "wallpaper not restored"

fresh "purge while the keys hold the slots warns"
export STUB_URI="file://$HOME/.local/share/gpaperd/slots/light"
run_installer --uninstall --purge
check "exits 0" [ "$rc" -eq 0 ]
check "warns" has_text "$err" "wallpaper not restored"

fresh "a paused daemon after install"
export XDG_CURRENT_DESKTOP=GNOME STUB_DESKTOP=GNOME STUB_ACTIVE=0
export STUB_STATUS="light: a.jpg
  12 items, 11 usable; paused: by user
dark: b.jpg
  12 items, 11 usable; paused: by user"
run_installer --version "$tag"
check "exits 0" [ "$rc" -eq 0 ]
check "names the resume" has_text "$out" "gpaperctl resume"

fresh "one style paused by the user after install"
export XDG_CURRENT_DESKTOP=GNOME STUB_DESKTOP=GNOME STUB_ACTIVE=0
export STUB_STATUS="light: a.jpg
  12 items, 11 usable
dark: b.jpg
  12 items, 11 usable; paused: by user"
run_installer --version "$tag"
check "exits 0" [ "$rc" -eq 0 ]
check "no resume hint" lacks_text "$out" "gpaperctl resume"

fresh "a daemon paused by the user under a key pause after install"
export XDG_CURRENT_DESKTOP=GNOME STUB_DESKTOP=GNOME STUB_ACTIVE=0
export STUB_STATUS="light: a.jpg
  12 items, 11 usable; paused: locked key, by user
dark: b.jpg
  12 items, 11 usable; paused: by user"
run_installer --version "$tag"
check "exits 0" [ "$rc" -eq 0 ]
check "names the resume" has_text "$out" "gpaperctl resume"

if [ "$failures" -gt 0 ]; then
    printf '%s failure(s)\n' "$failures" >&2
    exit 1
fi
printf 'install.sh: all %s cases passed\n' "$case_no"
