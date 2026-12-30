# A development bundle: plan

- **Status:** building. Asked by David, 4 December 2026, to unblock notifications (M5.6) before
  shipping (M6.1).
- **Why:** macOS ties notifications (permission, banners, their actions) to an app's bundle
  identifier, so `cargo run`'s bare binary gets none. M5.6 needs oyez as an `oyez.app`, not
  signed for anyone else: that is M6.1's (a Developer ID, notarization, a DMG, Homebrew).

## What it is

- `cargo xtask bundle [--release]` (`crates/xtask`, our own, no dependencies) builds `oyez` and
  `oyez`, then makes `target/<profile>/oyez.app`:
  - `Contents/MacOS/oyez` and `Contents/MacOS/oyez`, side by side: the app finds `oyez` beside
    itself, and the hooks Settings connects run that one.
  - `Contents/Resources/AppIcon.icns`, the icon (M1.9).
  - `Contents/Info.plist`: name oyez, identifier `local.oyez.dev` (development only; the
    release's comes with the domain, M6.3, in M6.1, so the two can sit side by side), version
    from the workspace, macOS 10.15.7 at least (GPUI's floor).
- Signed with this Mac's identity from the login keychain, so macOS keeps your answers across
  builds (below), else ad hoc (`codesign --sign -`), which `xtask bundle` says. `oyez` is signed
  first, then the app, and the app is verified (`codesign --verify --strict`). Built beside the
  old bundle and swapped in, so a failed build never leaves half an app.
- Open it with `open target/debug/oyez.app`, not its binary: launched by Launch Services it is
  the bundle macOS gives notifications to. Its environment is a launched app's, not a terminal's
  (panes start your login shell as before).

## To know

- Settings' connected profiles point at the `oyez` of the build that connected them; run from the
  bundle, Settings asks to reconnect once (they read "out of date") so its hooks run the bundle's
  `oyez`. Keep to one bundle (debug or release) so that stays put.
- An ad-hoc signed bundle gets banners: checked on David's Mac (macOS 26, 4 December 2026).
- **`cargo xtask install`** (David, 7 December 2026): the release bundle, made and copied into
  `/Applications` with `ditto` (its signature kept), beside the one there then swapped in, so a
  failure leaves the old one whole. Run it again after each change; reconnect agents once from the
  installed app so their hooks call its `oyez`.

## Privacy prompts, and why they came back

(`macos-privacy-prompts`, David, 9 December 2026.) macOS asked whether "oyez" may access the
Desktop, the Photos library, Apple Music and "data from other apps", and asked again after each
answer.

- **macOS asks the app a program runs in.** TCC holds the app that started a process responsible
  for it, so a shell, an agent, or a `find ~` in a pane that reads `~/Desktop`, `~/Pictures`,
  `~/Music` or `~/Library/Containers` is asked about as oyez, as Ghostty, iTerm and Terminal are.
  Checked by hand (`log show --predicate 'subsystem == "com.apple.TCC"'`, 30 December 2026, the
  eight hours the log held): every request charged to `local.oyez.dev` came from a program in a
  pane (Chrome for `xtask shot`, a headless Chromium, a `cargo test` binary), none from
  `oyez-app` itself. Its own reads keep out of those folders: the clones it finds in your home
  folder skip them (`task_folder::ASKED_BEFORE_READING`), and ⌘ over a path only asks the disk
  what it is (`links::kind_on_disk`, a `stat`, never a folder listed or a file read).
- **Signed ad hoc, each build was a new app to macOS.** TCC knows an ad hoc app by its code hash
  (`codesign -d -r-` says `designated => cdhash H"..."`), new at each build, so every Allow and
  Don't Allow was forgotten. Signed with an identity, it is known by its identifier and
  certificate, which stay.
- **The prompts said nothing.** `Info.plist` now holds a usage description for each folder and
  library macOS guards (`bundle::USAGE`): `A program in an oyez pane wants to read your Desktop.`
- **Nothing more in the app.** oyez neither asks for Full Disk Access nor explains macOS on
  screen. Granting it Full Disk Access in System Settings, as people do for their terminal, is
  yours; with a stable signature it is done once.

### This Mac's identity

`xtask bundle` and `xtask install` sign with the first of these the login keychain holds
(`security find-identity -v -p codesigning`), each the first of its kind: **`oyez Dev`**, else an
**Apple Development** identity, else the **Developer ID Application** identity the release signs
with (`bundle::local_identity`). No timestamp and no hardened runtime: the bundle is this Mac's
(the release's signing is `signing-and-release.md`'s). With none, the bundle is signed ad hoc and
says that macOS will ask again after each build; so does one whose key would not sign, with
`codesign`'s reason (`bundle::signed_for_this_mac`), so `xtask install` never fails for it.

The first bundle signed with an identity asks whether `codesign` may use its key, once for
`oyez` and once for the app: **Always Allow**. Allow alone asks again at every build
(checked 30 December 2026: each `codesign` waited on the dialog, 14 to 33 s).

Once the signature changes, macOS asks once more (its old answers were for the old one); after
that, answers stick.

To make `oyez Dev`, once, when you have neither Apple identity:

1. Keychain Access › Certificate Assistant › Create a Certificate…
2. Name `oyez Dev`, Identity Type **Self Signed Root**, Certificate Type **Code Signing**. Create.
3. In the login keychain, open the certificate, Trust › Code Signing: **Always Trust**, so
   `security find-identity -v` lists it as valid.
4. The next `cargo xtask bundle` asks whether `codesign` may use its key: **Always Allow**.

Undo: delete the `oyez Dev` certificate and its private key from Keychain Access; bundles go back
to ad hoc.
