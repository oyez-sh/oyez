//! `oyez.app` (`docs/plans/dev-bundle.md`): the app and `oyez` side by side, its icon and
//! `Info.plist`. Signed for this Mac, so macOS gives it what it gives an app (notifications), with
//! an identity from the keychain so it keeps what you allowed it across builds, else ad hoc; or with
//! the Developer ID, for every Mac once Apple has notarized it
//! (`xtask::release`, `docs/plans/signing-and-release.md`).

use std::path::{Path, PathBuf};
use std::process::Command;

/// The development bundle's identifier, so it is never taken for the release
/// (`release::IDENTIFIER`).
pub const IDENTIFIER: &str = "local.oyez.dev";
pub const NAME: &str = "oyez";
/// The app's binary, which macOS launches; the command, `oyez`, sits beside it.
pub const EXECUTABLE: &str = "oyez-app";
/// The packages a bundle is built from: the app, and the command beside it.
pub const PACKAGES: [&str; 2] = ["oyez-app", "oyez-cli"];
/// GPUI's floor.
pub const MINIMUM_MACOS: &str = "10.15.7";

/// How a bundle is signed: ad hoc, for this Mac alone, which macOS knows by its hash, new at each
/// build; with this Mac's identity (`local_identity`), which macOS knows across builds; or with
/// the Developer ID identity, with the hardened runtime and a secure timestamp, as notarization
/// asks. An identity is named by its certificate's SHA-1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signing<'a> {
    AdHoc,
    Local(&'a str),
    DeveloperId(&'a str),
}

impl Signing<'_> {
    /// `codesign`'s arguments, before the path it signs.
    pub fn args(&self) -> Vec<String> {
        let args: &[&str] = match self {
            Signing::AdHoc => &["--force", "--sign", "-", "--timestamp=none"],
            Signing::Local(sha1) => &["--force", "--sign", sha1, "--timestamp=none"],
            Signing::DeveloperId(sha1) => &["--force", "--sign", sha1, "--timestamp", "--options", "runtime"],
        };
        args.iter().map(|arg| arg.to_string()).collect()
    }

    /// `codesign`'s arguments for a disk image: no runtime, which is code's.
    pub fn disk_image_args(&self) -> Vec<String> {
        let mut args = self.args();
        if let Some(at) = args.iter().position(|arg| arg == "--options") {
            args.drain(at..at + 2);
        }
        args
    }
}

/// A signing identity in the keychain: its certificate's SHA-1, which `codesign` is given so
/// two certificates of the same name are never confused, and its name, to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub sha1: String,
    pub name: String,
}

/// The identities `security find-identity -v -p codesigning` says, in its order.
pub fn identities(found: &str) -> Vec<Identity> {
    // `  1) <SHA-1> "<name>"`, one a line.
    found
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.trim().split_once(") ")?;
            let (sha1, name) = rest.split_once(' ')?;
            let name = name.trim().strip_prefix('"')?.strip_suffix('"')?;
            Some(Identity { sha1: sha1.to_string(), name: name.to_string() })
        })
        .collect()
}

/// The self-signed certificate a development bundle is signed with first (`docs/plans/dev-bundle.md`).
pub const LOCAL_IDENTITY: &str = "oyez Dev";

/// What a development bundle is signed with, from what `security find-identity -v -p codesigning`
/// says: `oyez Dev`, else an Apple Development identity, the first of a kind. Never the Developer
/// ID: its key signs as you for every Mac, so only `xtask release` asks the keychain for it.
pub fn local_identity(found: &str) -> Option<Identity> {
    let rank = |name: &str| match name {
        LOCAL_IDENTITY => Some(0),
        _ if name.starts_with("Apple Development: ") => Some(1),
        _ => None,
    };
    // `min_by_key` keeps the first of equals: the first of a kind.
    let ranked = identities(found).into_iter().filter_map(|identity| Some((rank(&identity.name)?, identity)));
    ranked.min_by_key(|(rank, _)| *rank).map(|(_, identity)| identity)
}

/// What bundling says when it signs ad hoc, once.
pub const AD_HOC_SAID: &str = "signed ad hoc: macOS will ask again for what you allowed oyez after \
                               each build. Make an oyez Dev certificate once, as \
                               docs/plans/dev-bundle.md says, and it keeps your answers";

/// Makes a development bundle with `make`, signed with this Mac's `identity`, so macOS keeps what
/// you allowed it across builds; else, or when its key cannot sign, ad hoc: what to say of it.
pub fn signed_for_this_mac(
    identity: Option<&Identity>,
    mut make: impl FnMut(Signing) -> Result<(), String>,
) -> Result<String, String> {
    let Some(identity) = identity else {
        return make(Signing::AdHoc).map(|()| AD_HOC_SAID.to_string());
    };
    match make(Signing::Local(&identity.sha1)) {
        Ok(()) => Ok(format!("signed as {}, so macOS keeps what you allowed oyez", identity.name)),
        Err(why) => make(Signing::AdHoc).map(|()| {
            format!(
                "could not sign as {} ({why}): when macOS asks whether codesign may use its key, \
                 Always Allow.\n{AD_HOC_SAID}",
                identity.name
            )
        }),
    }
}

/// What macOS shows under its own words when a program in a pane reads what it guards: macOS asks
/// the app the program runs in, so oyez says it is not the one asking.
const USAGE: [(&str, &str); 7] = [
    ("NSDesktopFolderUsageDescription", "A program in an oyez pane wants to read your Desktop."),
    ("NSDocumentsFolderUsageDescription", "A program in an oyez pane wants to read your Documents."),
    ("NSDownloadsFolderUsageDescription", "A program in an oyez pane wants to read your Downloads."),
    ("NSRemovableVolumesUsageDescription", "A program in an oyez pane wants to read a removable drive."),
    ("NSNetworkVolumesUsageDescription", "A program in an oyez pane wants to read a network drive."),
    ("NSAppleMusicUsageDescription", "A program in an oyez pane wants to read your music library."),
    ("NSPhotoLibraryUsageDescription", "A program in an oyez pane wants to read your Photos library."),
];

/// The bundle's `Info.plist`: its identifier, the workspace's version, and what macOS says when a
/// pane reads what it guards.
pub fn info_plist(identifier: &str, version: &str) -> String {
    let pairs = [
        ("CFBundleIdentifier", identifier),
        ("CFBundleName", NAME),
        ("CFBundleDisplayName", NAME),
        ("CFBundleExecutable", EXECUTABLE),
        ("CFBundleIconFile", "AppIcon"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", version),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("LSMinimumSystemVersion", MINIMUM_MACOS),
        ("LSApplicationCategoryType", "public.app-category.developer-tools"),
        ("NSPrincipalClass", "NSApplication"),
    ]
    .into_iter()
    .chain(USAGE);
    let mut plist = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
        "<plist version=\"1.0\">\n<dict>\n",
    ));
    for (key, value) in pairs {
        plist.push_str(&format!("\t<key>{key}</key>\n\t<string>{}</string>\n", escaped(value)));
    }
    plist.push_str("\t<key>NSHighResolutionCapable</key>\n\t<true/>\n</dict>\n</plist>\n");
    plist
}

/// Text as XML holds it.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Makes the bundle at `app` from `binaries` (the app's first), `resources` (its icon,
/// `AppIcon.icns`, and the licences, each kept under its name) and `plist`: assembled
/// beside it, signed as `signing` says and verified, then swapped in, so a failure leaves the old
/// one whole.
pub fn make(app: &Path, binaries: &[&Path], resources: &[&Path], plist: &str, signing: Signing) -> Result<(), String> {
    let part = app.with_extension("app.part");
    let _ = std::fs::remove_dir_all(&part);
    if let Err(why) =
        assemble(&part, binaries, resources, plist).and_then(|()| sign(&part, binaries, signing, codesign))
    {
        let _ = std::fs::remove_dir_all(&part);
        return Err(why);
    }
    // The old one goes only once the new one is whole and signed.
    if app.exists() {
        std::fs::remove_dir_all(app).map_err(|e| format!("{}: {e}", app.display()))?;
    }
    std::fs::rename(&part, app).map_err(|e| format!("{}: {e}", app.display()))
}

/// `codesign` with `args` on `path`.
fn codesign(args: &[&str], path: &Path) -> Result<(), String> {
    let out = Command::new("codesign").args(args).arg(path).output().map_err(|e| format!("codesign: {e}"))?;
    match out.status.success() {
        true => Ok(()),
        false => Err(format!("codesign {}: {}", path.display(), String::from_utf8_lossy(&out.stderr).trim())),
    }
}

/// Copies the bundle `app` into `folder` (`/Applications`), keeping its signature (`ditto`): beside
/// the one there, then swapped in, so a failure leaves the old one whole. Where it went.
pub fn install(app: &Path, folder: &Path) -> Result<PathBuf, String> {
    let name = app.file_name().ok_or_else(|| format!("{} is no bundle", app.display()))?;
    let installed = folder.join(name);
    let part = installed.with_extension("app.part");
    let _ = std::fs::remove_dir_all(&part);
    let copied = Command::new("ditto").arg(app).arg(&part).output().map_err(|e| format!("ditto: {e}"))?;
    if !copied.status.success() {
        let _ = std::fs::remove_dir_all(&part);
        return Err(format!("ditto {}: {}", part.display(), String::from_utf8_lossy(&copied.stderr).trim()));
    }
    // The old one goes only once the new one is whole.
    if installed.exists() {
        std::fs::remove_dir_all(&installed).map_err(failed(&installed))?;
    }
    std::fs::rename(&part, &installed).map_err(failed(&installed))?;
    Ok(installed)
}

/// An IO error, said with the path it was about.
fn failed(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

fn assemble(part: &Path, binaries: &[&Path], resources: &[&Path], plist: &str) -> Result<(), String> {
    let contents = part.join("Contents");
    for folder in ["MacOS", "Resources"] {
        std::fs::create_dir_all(contents.join(folder)).map_err(failed(&contents))?;
    }
    let copy = |file: &Path, folder: &str| {
        let name = file.file_name().ok_or_else(|| format!("{} is not a file", file.display()))?;
        std::fs::copy(file, contents.join(folder).join(name)).map_err(failed(file))
    };
    for binary in binaries {
        copy(binary, "MacOS")?;
    }
    for resource in resources {
        copy(resource, "Resources")?;
    }
    std::fs::write(contents.join("Info.plist"), plist).map_err(failed(&contents))
}

/// Signs the helpers (`oyez`) first, then the app, which seals them; then verifies it.
fn sign(
    part: &Path,
    binaries: &[&Path],
    signing: Signing,
    mut codesign: impl FnMut(&[&str], &Path) -> Result<(), String>,
) -> Result<(), String> {
    let args = signing.args();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    for helper in binaries.iter().skip(1).filter_map(|binary| binary.file_name()) {
        codesign(&args, &part.join("Contents/MacOS").join(helper))?;
    }
    codesign(&args, part)?;
    codesign(&["--verify", "--strict"], part)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ad_hoc_signs_for_this_mac_alone_without_asking_apple_the_time() {
        assert_eq!(Signing::AdHoc.args(), ["--force", "--sign", "-", "--timestamp=none"]);
    }

    #[test]
    fn a_developer_id_signs_with_the_hardened_runtime_and_apple_s_timestamp() {
        let args = Signing::DeveloperId("0123ABCD").args();
        assert_eq!(args, ["--force", "--sign", "0123ABCD", "--timestamp", "--options", "runtime"]);
    }

    #[test]
    fn this_mac_s_identity_signs_without_asking_apple_the_time_or_the_runtime() {
        assert_eq!(Signing::Local("0123ABCD").args(), ["--force", "--sign", "0123ABCD", "--timestamp=none"]);
    }

    const FOUND: &str = r#"  1) 1111111111111111111111111111111111111111 "Developer ID Application: David Baussart (3HXXXXXXXX)"
  2) 2222222222222222222222222222222222222222 "Apple Development: David Baussart (XYZ)"
  3) 3333333333333333333333333333333333333333 "oyez Dev"
     3 valid identities found
"#;

    #[test]
    fn a_bundle_is_signed_with_oyez_dev_then_apple_development_never_the_developer_id() {
        assert_eq!(local_identity(FOUND).unwrap().name, "oyez Dev");
        let without_dev: String =
            FOUND.lines().filter(|line| !line.contains("oyez Dev")).map(|l| format!("{l}\n")).collect();
        assert_eq!(local_identity(&without_dev).unwrap().sha1, "2222222222222222222222222222222222222222");
        // The release's key, which signs as you for every Mac: only `xtask release` asks for it.
        let developer_id_only: String = FOUND.lines().take(1).map(|l| format!("{l}\n")).collect();
        assert_eq!(local_identity(&developer_id_only), None);
    }

    #[test]
    fn no_identity_to_sign_with_is_none() {
        assert_eq!(local_identity("     0 valid identities found\n"), None);
        let other = r#"  1) 4444444444444444444444444444444444444444 "Mac Installer Distribution: Someone (ABC)""#;
        assert_eq!(local_identity(other), None, "not one that signs an app");
    }

    #[test]
    fn an_identity_signs_and_says_so() {
        let identity = Identity { sha1: "0123ABCD".into(), name: "oyez Dev".into() };
        let mut tried = Vec::new();
        let said = signed_for_this_mac(Some(&identity), |signing| {
            tried.push(signing == Signing::Local("0123ABCD"));
            Ok(())
        });
        assert_eq!(tried, [true], "once, with the identity");
        assert_eq!(said.unwrap(), "signed as oyez Dev, so macOS keeps what you allowed oyez");
    }

    #[test]
    fn no_identity_signs_ad_hoc_and_says_macos_will_ask_again() {
        let mut tried = Vec::new();
        let said = signed_for_this_mac(None, |signing| {
            tried.push(signing == Signing::AdHoc);
            Ok(())
        })
        .unwrap();
        assert_eq!(tried, [true]);
        assert!(said.contains("ask again"), "no silent fallback: {said}");
        assert!(said.contains("docs/plans/dev-bundle.md"), "says where the one-time setup is: {said}");
    }

    #[test]
    fn an_identity_that_cannot_sign_falls_back_to_ad_hoc_saying_why() {
        let identity = Identity { sha1: "0123ABCD".into(), name: "oyez Dev".into() };
        let mut tried = Vec::new();
        let said = signed_for_this_mac(Some(&identity), |signing| {
            tried.push(signing == Signing::AdHoc);
            match signing {
                Signing::AdHoc => Ok(()),
                _ => Err("codesign x: errSecInternalComponent".into()),
            }
        })
        .unwrap();
        assert_eq!(tried, [false, true], "the identity first, then ad hoc");
        assert!(said.contains("oyez Dev"), "{said}");
        assert!(said.contains("errSecInternalComponent"), "says why: {said}");
        assert!(said.contains("Always Allow"), "says what to do: {said}");
        assert!(said.contains("ask again"), "{said}");
    }

    #[test]
    fn a_bundle_ad_hoc_cannot_make_is_an_error() {
        let failed = signed_for_this_mac(None, |_| Err("disk full".into()));
        assert_eq!(failed, Err("disk full".into()));
    }

    #[test]
    fn the_helper_is_signed_then_the_app_then_the_app_is_verified() {
        let mut ran: Vec<(Vec<String>, PathBuf)> = Vec::new();
        let mut codesign = |args: &[&str], path: &Path| {
            ran.push((args.iter().map(|arg| arg.to_string()).collect(), path.to_path_buf()));
            Ok(())
        };
        let (app, part) = (Path::new("/t/oyez-app"), Path::new("/t/oyez.app.part"));
        sign(part, &[app, Path::new("/t/oyez")], Signing::Local("0123ABCD"), &mut codesign).unwrap();
        let local = Signing::Local("0123ABCD").args();
        assert_eq!(
            ran,
            [
                (local.clone(), part.join("Contents/MacOS/oyez")),
                (local, part.to_path_buf()),
                (vec!["--verify".into(), "--strict".into()], part.to_path_buf()),
            ]
        );
    }

    #[test]
    fn a_codesign_failure_stops_the_signing() {
        let mut calls = 0;
        let mut codesign = |_: &[&str], _: &Path| {
            calls += 1;
            Err("codesign: no identity".to_string())
        };
        let why = sign(Path::new("/t/p"), &[Path::new("/t/a"), Path::new("/t/o")], Signing::AdHoc, &mut codesign);
        assert_eq!(why, Err("codesign: no identity".into()));
        assert_eq!(calls, 1);
    }

    #[test]
    fn the_info_plist_says_a_program_in_a_pane_is_asking_not_oyez() {
        let plist = info_plist(IDENTIFIER, "0.1.0");
        for (key, sentence) in [
            ("NSDesktopFolderUsageDescription", "A program in an oyez pane wants to read your Desktop."),
            ("NSDocumentsFolderUsageDescription", "A program in an oyez pane wants to read your Documents."),
            ("NSDownloadsFolderUsageDescription", "A program in an oyez pane wants to read your Downloads."),
            ("NSRemovableVolumesUsageDescription", "A program in an oyez pane wants to read a removable drive."),
            ("NSNetworkVolumesUsageDescription", "A program in an oyez pane wants to read a network drive."),
            ("NSAppleMusicUsageDescription", "A program in an oyez pane wants to read your music library."),
            ("NSPhotoLibraryUsageDescription", "A program in an oyez pane wants to read your Photos library."),
        ] {
            let pair = format!("\t<key>{key}</key>\n\t<string>{sentence}</string>\n");
            assert!(plist.contains(&pair), "{key}: {plist}");
        }
    }

    #[test]
    fn a_disk_image_is_signed_without_the_runtime_which_is_code_s() {
        assert_eq!(
            Signing::DeveloperId("0123ABCD").disk_image_args(),
            ["--force", "--sign", "0123ABCD", "--timestamp"]
        );
        assert_eq!(Signing::AdHoc.disk_image_args(), Signing::AdHoc.args());
    }
}
