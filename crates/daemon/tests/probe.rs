//! The just-in-time check against real image files and the real glycin
//! loaders.
//!
//! The files in `tests/fixtures` are 16 x 12 pixels, made with ImageMagick,
//! `cjxl`, `heif-enc` and `avifenc`. `truncated.png` is `tiny.png` cut inside
//! its pixel data. `corrupt.png` is `tiny.png` with its pixel data
//! overwritten; it has the same length. `huge.png` has a valid header that
//! claims 30000 x 30000 pixels. `notes.png` is text.
//!
//! Where glycin's sandbox cannot start, a file that passed the magic-byte
//! read still fails the check, as [`BadReason::Truncated`]: probed again
//! later. Every test that needs a decode asks [`decodes_here`] first and
//! asserts that failure instead of `Ok(())`.
//!
//! glycin only reads below the XDG directories: the loader configuration.
//! The one cache it writes is for the SVG loader, and no fixture is an SVG.

use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, SystemTime};

use gpaperd_core::catalog::BadReason;
use gpaperd_core::config::DEFAULT_MAX_PIXELS;
use gpaperd_daemon::probe::Prober;
use tempfile::TempDir;

/// Width times height of the `tiny` fixtures.
const TINY_PIXELS: u64 = 16 * 12;

/// Set in a child process that runs without a `bwrap` that works.
const NO_SANDBOX_VAR: &str = "GPAPERD_TEST_NO_SANDBOX";

/// Whether glycin can decode in its sandbox on this machine: asked of glycin
/// itself, not of the code under test.
///
/// Asked once, on a thread and in a runtime of its own. glycin stays with
/// the first runtime that uses it, so that runtime's driver keeps running
/// after the answer is sent. No test runtime may be the first, and the
/// driver must still be turning when those tests decode.
static DECODES_HERE: LazyLock<bool> = LazyLock::new(|| {
    let (send, recv) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build a tokio runtime");
        runtime.block_on(async {
            let mut loader = glycin::Loader::new(gio::File::for_path(fixture("tiny.png")));
            loader.sandbox_selector(glycin::SandboxSelector::Bwrap);
            // The image is dropped before the send, still inside this runtime.
            let decodes = loader.load().await.is_ok();
            let _ = send.send(decodes);
            // Leaving `block_on` would stop the driver glycin is bound to.
            std::future::pending::<()>().await
        });
    });
    recv.recv().expect("ask glycin")
});

fn decodes_here() -> bool {
    *DECODES_HERE
}

/// A prober for this test. Asks [`decodes_here`] first so this test's runtime
/// is not the one glycin stays with.
fn prober() -> Prober {
    // The keeper runtime has to be first. Its driver stays up for this process.
    let _keeper = decodes_here();
    Prober::new()
}

/// What a check of a file with an image's magic bytes must say: `decoded`
/// where glycin decodes, and a sandbox failure where it does not.
fn verdict_here(decoded: Result<(), BadReason>) -> Result<(), BadReason> {
    if decodes_here() {
        decoded
    } else {
        Err(BadReason::Truncated)
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// A copy of a fixture that was modified just now, as a file is that someone
/// still writes to.
fn fresh_copy(dir: &TempDir, name: &str) -> PathBuf {
    let copy = dir.path().join(name);
    fs::copy(fixture(name), &copy).expect("copy fixture");
    copy
}

/// A copy of a fixture that was modified an hour ago: nobody writes to it.
fn resting_copy(dir: &TempDir, name: &str) -> PathBuf {
    let copy = fresh_copy(dir, name);
    set_mtime(&copy, an_hour_ago());
    copy
}

fn an_hour_ago() -> SystemTime {
    SystemTime::now() - Duration::from_secs(60 * 60)
}

fn set_mtime(path: &Path, mtime: SystemTime) {
    let file = File::options().write(true).open(path).expect("open file");
    file.set_modified(mtime).expect("set mtime");
}

/// Replaces the content of `path` and keeps its stamp: same inode, same
/// size, same mtime.
fn swap_content_keeping_stamp(path: &Path, content_of: &str) {
    let before = fs::metadata(path).expect("stat file");
    let content = fs::read(fixture(content_of)).expect("read fixture");
    assert_eq!(content.len() as u64, before.len(), "same size");
    fs::write(path, content).expect("overwrite file");
    set_mtime(path, before.modified().expect("mtime"));
}

/// Asserts that glycin refused to decode the file. Where the sandbox cannot
/// start, asserts that same failure, not a pass on the magic bytes.
fn assert_undecodable(verdict: &Result<(), BadReason>) {
    if decodes_here() {
        assert!(
            matches!(verdict, Err(BadReason::Undecodable(text)) if !text.contains('\n')),
            "{verdict:?}"
        );
    } else {
        assert_eq!(verdict, &Err(BadReason::Truncated));
    }
}

#[tokio::test]
async fn image_of_every_format_with_a_loader_passes() {
    let passed = verdict_here(Ok(()));
    let prober = prober();

    for name in [
        "tiny.png",
        "tiny.jpg",
        "tiny.webp",
        "tiny.jxl",
        "tiny.heic",
        "tiny.avif",
    ] {
        let verdict = prober.check(&fixture(name), DEFAULT_MAX_PIXELS).await;

        assert_eq!(verdict, passed, "{name}");
    }
}

#[tokio::test]
async fn cut_off_file_that_was_just_written_is_truncated() {
    let truncated = verdict_here(Err(BadReason::Truncated));
    let dir = TempDir::new().expect("temp dir");
    let copying = fresh_copy(&dir, "truncated.png");

    let verdict = prober().check(&copying, DEFAULT_MAX_PIXELS).await;

    assert_eq!(verdict, truncated);
}

#[tokio::test]
async fn cut_off_file_that_rests_is_undecodable() {
    let dir = TempDir::new().expect("temp dir");
    let cut_off = resting_copy(&dir, "truncated.png");

    let verdict = prober().check(&cut_off, DEFAULT_MAX_PIXELS).await;

    assert_undecodable(&verdict);
}

/// `tiny.jpg` cut inside its scan, modified just now. glycin decodes it
/// without an error: the missing blocks come out grey.
fn cut_off_jpeg(dir: &TempDir) -> PathBuf {
    let jpeg = fs::read(fixture("tiny.jpg")).expect("read fixture");
    let cut_off = dir.path().join("cut.jpg");
    fs::write(&cut_off, &jpeg[..jpeg.len() - 4]).expect("write cut-off copy");
    cut_off
}

#[tokio::test]
async fn cut_off_jpeg_that_was_just_written_is_truncated() {
    let truncated = verdict_here(Err(BadReason::Truncated));
    let dir = TempDir::new().expect("temp dir");
    let copying = cut_off_jpeg(&dir);

    let verdict = prober().check(&copying, DEFAULT_MAX_PIXELS).await;

    assert_eq!(verdict, truncated);
}

#[tokio::test]
async fn cut_off_jpeg_that_rests_is_undecodable() {
    let dir = TempDir::new().expect("temp dir");
    let cut_off = cut_off_jpeg(&dir);
    set_mtime(&cut_off, an_hour_ago());

    let verdict = prober().check(&cut_off, DEFAULT_MAX_PIXELS).await;

    assert_undecodable(&verdict);
}

#[tokio::test]
async fn corrupt_file_is_undecodable() {
    let dir = TempDir::new().expect("temp dir");
    let corrupt = resting_copy(&dir, "corrupt.png");

    let verdict = prober().check(&corrupt, DEFAULT_MAX_PIXELS).await;

    assert_undecodable(&verdict);
}

#[tokio::test]
async fn text_file_with_an_image_name_is_not_an_image() {
    let verdict = prober()
        .check(&fixture("notes.png"), DEFAULT_MAX_PIXELS)
        .await;

    assert_eq!(verdict, Err(BadReason::NotAnImage));
}

#[tokio::test]
async fn file_that_is_not_there_is_missing() {
    let verdict = prober()
        .check(&fixture("no-such.png"), DEFAULT_MAX_PIXELS)
        .await;

    assert_eq!(verdict, Err(BadReason::Missing));
}

#[tokio::test]
async fn header_that_claims_more_than_max_pixels_is_too_large() {
    let too_large = verdict_here(Err(BadReason::TooLarge {
        width: 30000,
        height: 30000,
    }));

    let verdict = prober()
        .check(&fixture("huge.png"), DEFAULT_MAX_PIXELS)
        .await;

    assert_eq!(verdict, too_large);
}

#[tokio::test]
async fn image_of_exactly_max_pixels_passes() {
    let passed = verdict_here(Ok(()));

    let verdict = prober().check(&fixture("tiny.png"), TINY_PIXELS).await;

    assert_eq!(verdict, passed);
}

#[tokio::test]
async fn image_of_one_pixel_more_than_max_pixels_is_too_large() {
    let too_large = verdict_here(Err(BadReason::TooLarge {
        width: 16,
        height: 12,
    }));

    let verdict = prober().check(&fixture("tiny.png"), TINY_PIXELS - 1).await;

    assert_eq!(verdict, too_large);
}

#[tokio::test]
async fn file_with_the_stamp_of_a_passed_check_is_not_decoded_again() {
    let passed = verdict_here(Ok(()));
    let dir = TempDir::new().expect("temp dir");
    let image = resting_copy(&dir, "tiny.png");
    let prober = prober();
    let first = prober.check(&image, DEFAULT_MAX_PIXELS).await;
    swap_content_keeping_stamp(&image, "corrupt.png");

    let second = prober.check(&image, DEFAULT_MAX_PIXELS).await;

    assert_eq!((first, second), (passed.clone(), passed));
}

#[tokio::test]
async fn another_prober_decodes_the_file_itself() {
    let passed = verdict_here(Ok(()));
    let dir = TempDir::new().expect("temp dir");
    let image = resting_copy(&dir, "tiny.png");
    let first = prober().check(&image, DEFAULT_MAX_PIXELS).await;
    swap_content_keeping_stamp(&image, "corrupt.png");

    let second = prober().check(&image, DEFAULT_MAX_PIXELS).await;

    assert_eq!(first, passed);
    assert_undecodable(&second);
}

#[tokio::test]
async fn remembered_size_is_checked_against_the_max_pixels_of_each_call() {
    let passed = verdict_here(Ok(()));
    let too_large = verdict_here(Err(BadReason::TooLarge {
        width: 16,
        height: 12,
    }));
    let dir = TempDir::new().expect("temp dir");
    let image = resting_copy(&dir, "tiny.png");
    let prober = prober();
    let first = prober.check(&image, DEFAULT_MAX_PIXELS).await;
    swap_content_keeping_stamp(&image, "corrupt.png");

    let second = prober.check(&image, TINY_PIXELS - 1).await;

    assert_eq!(first, passed);
    assert_eq!(second, too_large);
}

#[tokio::test]
async fn failed_decode_is_remembered_too() {
    let dir = TempDir::new().expect("temp dir");
    let image = resting_copy(&dir, "corrupt.png");
    let prober = prober();
    let first = prober.check(&image, DEFAULT_MAX_PIXELS).await;
    swap_content_keeping_stamp(&image, "tiny.png");

    let second = prober.check(&image, DEFAULT_MAX_PIXELS).await;

    assert_undecodable(&first);
    assert_eq!(second, first);
}

#[tokio::test]
async fn changed_file_is_decoded_again() {
    let passed = verdict_here(Ok(()));
    let dir = TempDir::new().expect("temp dir");
    let image = resting_copy(&dir, "corrupt.png");
    let prober = prober();
    let first = prober.check(&image, DEFAULT_MAX_PIXELS).await;
    fs::copy(fixture("tiny.png"), &image).expect("repair the file");

    let second = prober.check(&image, DEFAULT_MAX_PIXELS).await;

    assert_undecodable(&first);
    assert_eq!(second, passed);
}

#[tokio::test]
async fn checks_at_the_same_time_all_get_their_answer() {
    let passed = verdict_here(Ok(()));
    let too_large = verdict_here(Err(BadReason::TooLarge {
        width: 30000,
        height: 30000,
    }));
    let prober = prober();
    let (tiny, huge) = (fixture("tiny.png"), fixture("huge.png"));

    let (first, second, third) = tokio::join!(
        prober.check(&tiny, DEFAULT_MAX_PIXELS),
        prober.check(&tiny, DEFAULT_MAX_PIXELS),
        prober.check(&huge, DEFAULT_MAX_PIXELS),
    );

    assert_eq!((first, second, third), (passed.clone(), passed, too_large));
}

#[tokio::test]
async fn without_bwrap_a_check_does_not_pass() {
    if is_child_without_sandbox() {
        assert_missing_sandbox_is_not_a_pass().await;
    } else {
        let empty_dir = TempDir::new().expect("temp dir");
        expect_child_to_pass("without_bwrap_a_check_does_not_pass", empty_dir.path());
    }
}

/// glycin itself would go on without a sandbox here. The check must not.
#[tokio::test]
async fn with_a_bwrap_that_may_not_make_namespaces_a_check_does_not_pass() {
    if is_child_without_sandbox() {
        assert_missing_sandbox_is_not_a_pass().await;
    } else {
        let bin_dir = TempDir::new().expect("temp dir");
        install_script(&bin_dir, "bwrap", REFUSING_BWRAP);
        expect_child_to_pass(
            "with_a_bwrap_that_may_not_make_namespaces_a_check_does_not_pass",
            bin_dir.path(),
        );
    }
}

/// A sandbox that failed once is tried again: the known-good decode may only
/// have timed out, or `bwrap` was fixed meanwhile.
#[tokio::test]
async fn sandbox_that_works_later_is_used_by_a_later_check() {
    if is_child_without_sandbox() {
        assert_sandbox_is_tried_again().await;
    } else {
        let Some(bwrap) = bwrap_on_path().filter(|_| decodes_here()) else {
            // Without a bwrap that works here, a later start cannot be staged.
            eprintln!(
                "skipped: no bwrap on PATH, or glycin cannot decode here \
                 (probe::tests covers the retry without bwrap)"
            );
            return;
        };
        let bin_dir = TempDir::new().expect("temp dir");
        install_script(&bin_dir, "bwrap", REFUSING_BWRAP);
        let forward = format!("#!/bin/sh\nexec '{}' \"$@\"\n", bwrap.display());
        install_script(&bin_dir, WORKING_BWRAP, &forward);
        expect_child_to_pass(
            "sandbox_that_works_later_is_used_by_a_later_check",
            bin_dir.path(),
        );
    }
}

/// A `bwrap` stand-in that fails as bwrap does in a container that blocks
/// namespaces.
const REFUSING_BWRAP: &str =
    "#!/bin/sh\necho 'bwrap: No permissions to create a new namespace' >&2\nexit 1\n";

/// File name of a stand-in that runs the real `bwrap`. The child renames it
/// to `bwrap` once its first check has failed.
const WORKING_BWRAP: &str = "bwrap.works";

fn install_script(bin_dir: &TempDir, name: &str, script: &str) {
    let path = bin_dir.path().join(name);
    fs::write(&path, script).expect("write the bwrap stand-in");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
        .expect("make the bwrap stand-in executable");
}

fn bwrap_on_path() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join("bwrap"))
        .find(|bwrap| bwrap.is_file())
}

/// What the child of [`sandbox_that_works_later_is_used_by_a_later_check`]
/// must see: refused while bwrap fails, passed once it works.
async fn assert_sandbox_is_tried_again() {
    assert!(!decodes_here(), "the child must not have a sandbox");
    let checker = prober();
    let image = fixture("tiny.png");
    let refused = checker.check(&image, DEFAULT_MAX_PIXELS).await;
    let bin_dir = PathBuf::from(std::env::var_os("PATH").expect("the child's PATH"));
    fs::rename(bin_dir.join(WORKING_BWRAP), bin_dir.join("bwrap"))
        .expect("put the working bwrap in place");

    let passed = checker.check(&image, DEFAULT_MAX_PIXELS).await;

    assert_eq!((refused, passed), (Err(BadReason::Truncated), Ok(())));
}

fn is_child_without_sandbox() -> bool {
    std::env::var_os(NO_SANDBOX_VAR).is_some()
}

/// Starts the test `name` again as a child process whose `PATH` is only
/// `path_dir`, and asserts that it passed. The child tells itself apart by
/// `NO_SANDBOX_VAR`.
fn expect_child_to_pass(name: &str, path_dir: &Path) {
    let output = Command::new(std::env::current_exe().expect("path of the test binary"))
        .args([name, "--exact", "--nocapture"])
        .env("PATH", path_dir)
        .env(NO_SANDBOX_VAR, "1")
        .output()
        .expect("run the child test process");
    let report = String::from_utf8_lossy(&output.stdout);
    // A name that matches no test runs none, and that is a success too.
    assert!(
        output.status.success() && report.contains("1 passed"),
        "child failed:\n{report}{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// What a child process without a sandbox must see: an image that only a
/// decode would refuse does not pass, and a non-image is still not an image.
async fn assert_missing_sandbox_is_not_a_pass() {
    assert!(!decodes_here(), "the child must not have a sandbox");
    let checker = prober();
    let failed = Err(BadReason::Truncated);

    let corrupt = checker
        .check(&fixture("corrupt.png"), DEFAULT_MAX_PIXELS)
        .await;
    let huge = checker
        .check(&fixture("huge.png"), DEFAULT_MAX_PIXELS)
        .await;
    let text = checker
        .check(&fixture("notes.png"), DEFAULT_MAX_PIXELS)
        .await;

    assert_eq!(
        (corrupt, huge, text),
        (failed.clone(), failed, Err(BadReason::NotAnImage))
    );
}
