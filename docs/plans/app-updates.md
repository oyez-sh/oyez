# Updates and what's new: plan

- **Status:** planned (David, 12 December 2026). **Runs beside M6.1**
  (`docs/plans/signing-and-release.md`, under way): the app's side needs no signing and is built
  now; the publish steps join M6.1's `xtask release` once it exists. M6.1's signed builds for
  David and friends can go out before this; its first public build waits on the first slice
  below (M6.1 call 4), so every copy anyone installs already knows where to look.

## The first slice, in the first public build

Only what an old copy cannot get later: **the check** (the feed's address and both public keys,
compiled in), **the status bar line** and **its update action**. Everything else reaches users
through an update: the banner (a later build knows its own headline), `installed · restart`,
Settings › General's switch (both wait on a drawing). A copy without the check is not stranded:
`brew upgrade` and the site still update it; it is only never told.

**Built (13 December 2026):** `core::updates` (the feed read, versions, the words, the fetch,
Homebrew's upgrade, the keys) and `app/src/updates.rs` (the signature by the Security framework,
the daily check of a release, **Check for updates** in the app menu and the palette, the status
bar's line and *update*), and Settings › General (`oyez-settings-general`: the switch, kept in
`settings.json` as `general.check_updates`, and the version with *check now* and how this copy
updates). One Homebrew had not yet says `Homebrew has no oyez 0.4 yet: try again later`, read
from the bundle's `Info.plist` on disk.
- **Task:** `oyez/app-updates` (M6.2).

**Built (14 December 2026, `oyez/app-updates-itself`):** Homebrew whenever it is on the Mac, and
restart in one click (David, after 0.1.0 to 0.1.1: "clicking update opens github, then the user
needs to place the DMG file again in the applications folder ... this flow can't work").
- **A download on a Mac with Homebrew** (`/opt/homebrew/bin/brew` or `/usr/local/bin/brew`, the
  prefixes Homebrew supports) is moved to Homebrew by its next *update*:
  `brew install --cask --force oyez-sh/tap/oyez`, the same app at the same path (its identifier,
  so its settings, permissions and agents' hooks, kept), Homebrew's from then on. Said as an
  upgrade is, `updating oyez to 0.4`. Settings › General says `Downloaded: the next update moves
  it to Homebrew, then updates run brew upgrade --cask oyez.` A `brew` found only on the login
  shell's `PATH` is not looked for: a prefix Homebrew does not support, and a shell started at
  every launch to find it.
- **`brew` is run by its path** (`/opt/homebrew/bin/brew upgrade --cask oyez`), still in the
  login shell for its environment: a Homebrew whose `shellenv` was never added to the shell's
  rc (common on a fresh install) updates all the same.
- **`oyez 0.4 installed · restart`**: *restart* quits oyez and opens it again from its bundle,
  the new version. With an agent working or a hook running (as ⌘Q asks, any vault), the line asks
  first, `2 agents working · restart anyway?`, *restart anyway?* in coral; it goes back after 5 s.
  The new oyez is opened by a small `sh` started at the click, waiting on a pipe whose other end
  oyez holds: the system closing it as oyez exits is what runs `open -n`, nothing polled
  (`core::updates::when_gone`).
- **Restart cannot keep agents working:** their terminals live in the app's process (§6, "Nothing
  stops them but quitting ... installing a new oyez end[s] them"). They come back as at any launch
  (Settings › Agents › Bring agents back at launch, or as their space opens). Keeping them across
  a restart waits on the helper process of `docs/plans/background-agents.md`'s D.
- Not built: the bundle watcher of step 3 below (a `brew upgrade` run in a terminal is not seen
  until the next launch), and *show output* on a failed update.

## oyez updates itself (14 December 2026)

**It reverses the call below** (David, 14 December 2026, after 0.1.0 to 0.1.1 by the DMG: "I'm
going to release a lot of updates, this flow can't work"). *update* installs the release in one
click whoever installed oyez: Homebrew when it is on the Mac (above), else oyez itself, as
Homebrew would, only in the simple case. Built in `core::install`.

1. **The feed names the DMG**: line 1 gains `"dmg":{"url":...,"sha256":...}`, the release's
   `oyez.dmg` on GitHub and the SHA-256 GitHub says it serves (`gh release view`'s asset digest,
   `xtask release`). Covered by the signature like the rest. A `url` anywhere but
   `https://github.com/xd4v/oyez/releases/download/` (or, from the release after 0.3.0, the same at
   `oyez-sh/oyez`, where the repo moved: `decisions.md` §14) refuses the feed whole (as a foreign
   `notes`); a `sha256` that is not one leaves the DMG out, and that copy opens the page as before.
   Older copies ignore the key.
2. ***update*** with no Homebrew: the copy must be one oyez can replace, else it says why in coral
   with *download* (the release's page): `oyez could not update: it is not in Applications` (run
   from Downloads or the DMG, which macOS runs from a hidden place of its own, App Translocation),
   `oyez could not update: /Applications is not yours to change` (a Standard account, another
   user's copy). Then, off the UI thread, said as `updating oyez to 0.4`:
   - downloaded with the system's `curl` to `~/Library/Caches/oyez/updates/`, HTTPS only, at
     most 512 MB and 30 minutes, gone after either way;
   - **its SHA-256** (CommonCrypto) must be the feed's;
   - opened read-only out of sight (`hdiutil attach -nobrowse`), its `oyez.app` copied with
     `ditto` beside the copy running (`.oyez-update.app` in the same folder), the DMG put away;
   - **the copy is checked, not the DMG**: `codesign --verify --deep --strict` against
     `anchor apple generic and identifier "sh.oyez.app" and certificate leaf[subject.OU] =
     "3HSSNU456Z"` (a Developer ID of oyez's team, as oyez), `spctl --assess --type execute`
     (Gatekeeper), and its version must be the feed's;
   - **swapped in one step** (`renamex_np`, `RENAME_SWAP`): a crash or a power cut leaves the old
     app or the new one, never half of each; the old one, beside it now, is taken away. One left
     by an update cut short is cleared at the next.
   - Then `oyez 0.4 installed · restart`, as for Homebrew. Any failure says why in coral with
     *download*, and nothing has changed (`the download is not the release the feed names`,
     `the new oyez is not signed by its developer`, `Gatekeeper refused the new oyez`, curl's
     words). A Homebrew failure offers *download* too.
3. **The updater a bug cannot strand:** every failure keeps *download*; Homebrew copies never run
   this code; and **each release's review runs it** (`xtask release`, after Gatekeeper's verdict:
   `oyez's own update puts the DMG in place`) on the DMG it just made, with a release's trust, so a
   release its own updater refuses is never published. Checked against the real v0.1.1 DMG
   (`core/tests/install.rs`, ignored: it needs the network): downloaded, checked and in place in
   4.6 s.
4. **Every past release's updater is asked too** (David, 14 December 2026: "This can't break,
   else we're fucked"). The code that runs is the one in the copies already out, not this
   release's: `oyez install-release <dmg> <sha256> <version> <path to oyez.app>` (not in the help)
   runs a release's own updater, with a release's trust, and `xtask release --upgrades` runs each
   past release's on the new DMG, in a folder of its own, beside its check that old copies read
   new files. A refusal stops the release. A release older than the command (0.1.0, 0.1.1) answers
   `unknown command` (exit 2; the command itself never exits 2) and is said, not asked: from the
   release after the first that has it, every release is checked by every updater before it.
- **To try it before a release** (a development build only): `OYEZ_SHOW_UPDATE=real` announces a
  real release out with its DMG (`core::updates::TRY_WITH`, v0.1.1), and `OYEZ_UPDATE_AS=itself`
  takes the copy as a download on a Mac without Homebrew, so *update* puts the real signed
  release in place of the development bundle it runs from, and *restart* opens it.
- **No quarantine prompt:** what `curl` downloads is not marked as from the Internet, and oyez has
  run Gatekeeper's check itself, so the new oyez opens without macOS asking.
- **What it does not do:** ask an admin password for a folder not yours (Sparkle's one gain over
  this, not worth a framework): that copy gets *download*. No update without your click.
- Nothing comes in: Apple's own tools (`curl`, `hdiutil`, `ditto`, `codesign`, `spctl`) and two
  system calls (`renamex_np`, CommonCrypto's SHA-256), as the release itself is made.

## The call: oyez tells you, and Homebrew installs (12 December 2026, reversed above)

~~**There is no updater inside oyez.**~~ The app reads a small signed file on `oyez.sh` saying what
the latest version is, and says so in the status bar. Homebrew (or a download from the site)
installs it. ~~Sparkle 2 driving the install from inside the app~~ and ~~cargo-packager's
updater~~: weighed and not taken (David, 12 December 2026: "much safer").

- **The app never downloads or runs code.** What you install is checked by what checked your
  first install: Apple's notarization and Gatekeeper, and Homebrew's SHA-256 of the DMG. A hacked
  feed can make oyez say something; it cannot put anything on your Mac.
- **Nothing comes in.** No framework, no XPC helpers, no privileged installer, no HTTP stack. The
  fetch is the system's `curl`, as avatars are fetched (HTTPS only, bounded in time and size),
  and the signature check is the Security framework (`objc2-security`), already built through
  GPUI's macOS layer: two generated modules more, no new crate.
- **No updater bugs.** Replacing a running bundle, translocation, an `/Applications` owned by
  another user, a half-finished download: the hard part of an updater, and the one bug users
  cannot be updated out of, is Homebrew's and Finder's, not ours.
- **The cost, accepted:** an update takes a click, so some copies lag. Homebrew is the main way
  in (`brew install --cask oyez`), where updating is that one click, and a routine `brew upgrade`
  picks oyez up too.

## The count (David, 28 December 2026, `oyez/update-check-ping`)

How many copies are in use a day, and on which versions, as a by-product of the check: no ID, so
no two checks can be tied together. The site's half (`oyez-site/update-check-endpoint`):
`https://oyez.sh/latest` serves `releases/latest.txt` byte for byte, and for a `v` the feed lists,
keeps one row, the time and that version, in Turso; nothing about the request is stored.

- **A copy after 0.3.0 asks `oyez.sh/latest`** (`core::updates::CHECK`); one before keeps asking
  `releases/latest.txt`, uncounted, which stays served and updated by each release.
- **A check of its own says its version** (`?v=0.4.0`) **once a UTC day**: the day of the last
  one counted is kept in oyez's folder (`update-checked`, one line, `2026-12-29`) and by the run,
  so a file not written never makes it counted twice. A release checks 5 seconds after launch and
  every hour after, whatever the day (31 December 2026, `oyez/update-notice-always-shown`), and
  only the first answered of a UTC day says its version (`core::updates::due`); every other asks
  without it. Hourly, not at midnight, as a timer's clock stops while the Mac sleeps, and a check
  that failed is tried again within the hour. A UTC day, not the local one, so each check lands
  in one day of the count.
- **Check for updates asks without a version**, so it is not counted, and leaves the day as it
  was. `xtask release --published` asks the same way.
- **Counting never hides an update:** when `oyez.sh/latest` gives no release oyez reads (not
  reached, refused), the same check reads `releases/latest.txt`. Answered but refused, the day is
  done all the same: the site counted it.
- **The user agent is `oyez`**, for the feed and the DMG alike: no version, no OS, nothing of
  the Mac.
- Settings › General's **Check for updates automatically**, off: no request of its own at all.

## The feed

`https://oyez.sh/releases/latest.txt` (and `https://oyez.sh/latest`, the same bytes), two lines: **the first is the release, the second its
signature.**

```
{"version":"0.4.0","headline":"Reorder kanban boards","notes":"https://oyez.sh/releases/0.4.0"}
MEUCIQDf...base64...
```

- **Line 1** is JSON, read by `oyez-core`'s own parser: `version` (`major.minor.patch`),
  `headline` (what a user would feel, at most 140 characters), `notes` (its page on the site).
  Unknown keys are ignored, so a field can be added later (`minimum_macos`) without breaking old
  copies.
- **`earlier`** (David, 13 December 2026, `oyez-update-hover`): the releases before it, newest
  first, each `{"version":"0.2.0","headline":"..."}`, read from `CHANGELOG.md`, the 20 newest.
  Hovering the status bar's `is out · update` lists the latest and those of `earlier` above the
  running version, each a link to its notes (`https://oyez.sh/docs/releases/<version>`, where
  `xtask release` puts them); a copy older than all 20 ends the list with `earlier releases ↗`,
  the site's list of releases (`https://oyez.sh/docs/releases/`). Old copies ignore the key; an
  entry a copy cannot read is left out, and the rest read. Every headline at its longest, the
  feed stays within the 16 KB every copy reads (a test in `xtask`). **Built (13 December 2026):**
  `core::updates::brings` decides the rows, `app/src/updates.rs` draws the card.
- **Line 2** is an ECDSA P-256 signature over line 1's exact bytes (SHA-256, X9.62 DER, base64):
  what `openssl dgst -sha256 -sign` writes and `SecKeyVerifySignature` checks. Signing the bytes
  as served means nothing is put in canonical form, and one file means the release and its
  signature can never be read from two different deploys.
- **Refused whole** when the signature does not verify, when `notes` is not on
  `https://oyez.sh/`, or when line 1 does not read. A refused feed is said in coral (below); it is
  never half used.
- **Never backward:** a version not above the running one is "up to date". An old feed replayed
  can only delay a notice.
- **Room for a beta:** `releases/beta.txt` later, beside it; one feed for now.

### The keys

- **What they protect:** the announcement, not the release. Whoever controls what `oyez.sh`
  serves (a lapsed domain bought by someone else, the registrar, the site's repo or one of its
  npm dependencies, the Vercel account) cannot make a copy announce anything without the key,
  which is never on the site. What installs is proven by the Developer ID and notarization.
- One key pair signs the feed, made once with `openssl` in memory (13 December 2026). The
  private half lives in David's login Keychain (`oyez feed key`), read by
  `security find-generic-password -w` at publish and piped to `openssl`; never written to disk
  in the clear, never in the repo or CI.
- **A spare pair** made with it; its private half is only in the backup, unused.
- **The backup:** both private halves in one text file encrypted with a passphrase David keeps
  (`openssl enc -aes-256-cbc -pbkdf2 -iter 1000000 -a`, LibreSSL, so any Mac opens it), on his
  personal Google Drive. Opened with the same command and `-d`.
  **Both public halves are compiled into the app** (`core::updates::FEED_KEYS`), and a feed
  signed by either verifies. A lost or leaked key is replaced by the spare in the next release,
  without stranding a copy.
- Losing both is not a disaster: installed copies stop hearing of updates, and `brew upgrade`
  still updates them.

## What the app does

1. **It checks** 5 seconds after launch and every hour after, and when you choose
   **oyez › Check for updates** (the app menu, §6) or the palette's **Check for updates**. Off
   the UI thread. Only release builds check on their own (`sh.oyez.app`); the development bundle
   never does. What is sent is the request itself, as `oyez` (no version, nothing of the Mac),
   and, from a check of its own, the version running: `oyez.sh/latest?v=0.4.0`, which the site
   counts (below, The count), once a UTC day.
2. **A newer version** puts one quiet line in the status bar: `oyez 0.4 is out · update`.
   *update* is the one part you can act on, in blue. The line stays until oyez runs that version
   or a newer one: no later check, answer or failure takes it away (31 December 2026). The
   last feed that verified is kept (`update-feed`, beside `update-checked`) and verified again
   at launch, so the line is back at once, offline too; a file changed by hand reads as none.
   - **Installed with Homebrew** (its `Caskroom/oyez` under `/opt/homebrew` or `/usr/local`):
     *update* runs `brew upgrade --cask oyez` in the background, with the login shell's `PATH`,
     and the line says `updating oyez to 0.4`. A brew that fails says
     `oyez could not update: <brew's last line> · show output` in coral; the click shows its whole
     output in the file reader.
   - **Installed from the DMG on a Mac with Homebrew**: *update* runs
     `brew install --cask --force oyez-sh/tap/oyez`, said the same way, and the copy is
     Homebrew's from then on (14 December 2026, above).
   - **Installed from the DMG, no Homebrew** (anything else): oyez puts the release in place
     itself (14 December 2026, "oyez updates itself" above). ~~*update* opens
     `https://github.com/xd4v/oyez/releases/latest` in the browser~~, now only when it cannot.
     Never the site: nothing the app points you at depends on `oyez.sh` (David, 13 December 2026).
3. **A newer oyez on disk**, however it got there (the click above, a `brew upgrade` in a
   terminal, a DMG dragged over), says `oyez 0.4 installed · restart`. The app watches its own
   bundle's `Contents/Info.plist` with the vault's file watcher; it never polls.
4. **Restart never cuts an agent off** (§6: quitting ends every pane's process). It is only ever
   your click: with agents working it asks first, `2 agents working · restart anyway?`; then oyez
   quits and opens again from its bundle's path, and agent sessions reattach where their harness
   can, as at any launch. Nothing restarts on its own, and a quit simply leaves the new version
   for the next launch.
5. **Asked from the menu**, the check always answers: `oyez is up to date`, or
   `could not check for updates: <why>` (curl's words, `Could not resolve host: oyez.sh`), in
   grey, gone after 5 s as a pull's note is (you just asked, so you saw it). A check asked while
   one runs joins it. **On its own**, a feed it cannot reach (offline, the site down) says
   nothing and is tried at the next check: it is not something you did, and a coral line every
   offline morning would teach you to ignore coral. A feed that is refused (signature, foreign
   link) is said in coral, at the status bar's left, until a check finds it right:
   `oyez's update feed did not verify, ignored`.
6. **Settings › General**: `Check for updates automatically` (on), with one line under it:
   `oyez looks for a new version at launch, then every hour. Once a day it sends the version you
   run, and nothing else.` Off, only the menu checks, and the line says what that costs instead
   (David, 31 December 2026): `oyez does not look for new versions on its own, so you may miss a
   security fix. Check for updates, in the oyez menu, still looks.`

### The cask

- `auto_updates` is left out (false), so `brew upgrade` and `brew outdated` see oyez. (M6.1's
  plan says `auto_updates true`, written for Sparkle: it changes with this.)
- **It never says `uninstall quit:`**, which would make Homebrew quit oyez, and every agent in it,
  to upgrade it. Brew replaces the bundle under the running app (a new inode, so the running code
  is untouched); the app carries on until you restart.
- For that moment, the `oyez` an agent's hook runs (`Contents/MacOS/oyez`) is the new one talking
  to the old app: the socket's version line (§10) keeps them from misreading each other. Checked
  on a real upgrade with agents working before M6.1 ships.

## What's new: one banner, a link out

(David, 12 December 2026: "the release notes in the app are loud"; "just a small banner, with a
link ↗". 30 December 2026: "calm and possible to skip"; 31 December 2026: `new in 0.4 ↗`, the
headlines under the pointer. Drawn: `oyez-whats-new`. Built: `core::whats_new`, `app::whats_new`.)

- **The first launch of a new version** says `new in 0.4 ↗` at the status bar's right, the arrow
  blue, then `×`. A click opens the newest release's notes on the site, in the browser; the pointer
  on it shows the update card's rows for each release since the version last launched
  (`new since 0.3.0`), each opening its own. Clicked or closed, it is gone; it lasts that launch.
- **The build knows its headlines**: the app compiles in the `CHANGELOG.md` it was built with,
  its own entry and the ones before it, so nothing is fetched, and a DMG install says it too.
  `xtask release` refuses a version without a headline, so every release has one.
- The version last launched is kept in oyez's folder (`updates.json`, `{"launched":"0.4.0"}`),
  written as the launch starts, the newest kept. No banner on the very first launch (no
  `settings.json` yet: that is the welcome's), nor on a downgrade, nor for a version the
  changelog has no headline for. A Mac that ran oyez before `updates.json` existed is new since
  the release before this one.
- `OYEZ_SHOW_WHATS_NEW=0.1.0` in a development build says it as if 0.1.0 were the last
  launched, keeping nothing.

### The notes, on the site

- One page per release on `oyez-site` (`/releases/<version>`), in the site's voice. For now plain
  text from `CHANGELOG.md`; images and richer release logs later (David, 12 December 2026: "for
  now lets keep it simple"). The app only ever links to it.
- `CHANGELOG.md` in this repo is the source: one entry per version, its first line the headline.

```markdown
## 0.4.0 · 2026-12-20
Reorder kanban boards

- Drag a board in the sidebar to put it where you want it.
- ...
```

## Publishing: `cargo xtask release`

M6.1's command (`docs/plans/signing-and-release.md`), which this adds to; still no dependency
(the feed's signing is `openssl` and `op`, run as programs). **A dry run by default.**

1. Reads `CHANGELOG.md`'s top entry: its version and headline. Refuses a version without a
   headline, or not above the one `latest.txt` says now.
2. Builds the release bundle with that version and headline compiled in, then M6.1's steps:
   Apple's own `codesign`, `notarytool`, `stapler` and `hdiutil` (M6.1 call 2), the DMG.
3. Writes `latest.txt`: line 1 from the entry, line 2 signed with the key from the Keychain, then
   checks it as the app does, with the app's own `core::updates` code and keys.
4. Prints what it would publish, and stops.

`cargo xtask release --publish` asks once, then publishes in this order, so nothing is announced
before it is there:

1. The DMG to a GitHub Release on `oyez-sh/oyez` (public; `xd4v/oyez` until 29 December 2026), as M6.1 does.
2. The cask in M6.1's tap (its call 5): its version and the DMG's SHA-256.
3. Added here: one commit to `oyez-site`: the release's page and `releases/latest.txt`, pushed; Vercel
   deploys both at once.

**A bad release** is taken back by putting the previous `latest.txt` back (copies that have not
updated never hear of it); copies that have it get the fix as the next version, as nothing goes
backward.

## Decided once, before the first public build

- **The feed:** `https://oyez.sh/releases/latest.txt` (the domain is bought, David, 12 December
  2026).
- **The bundle identifier:** `sh.oyez.app`, M6.1's call 1. Changing it later loses settings,
  notification permission and the cask's tracking.
- **The feed keys:** the pair and the spare, both public halves compiled in.
- **Downloads:** GitHub Releases on `oyez-sh/oyez` (public); the app links to
  `releases/latest` there. The site's own download button may link wherever it likes.

## Built test-first

- `core::updates` (pure, no IO): reading `latest.txt` from a `&str` into a release or why not;
  comparing versions; the link rule; what the status bar says in each state (`update_said`);
  whether the banner shows (`banner_for(running, last_launched, headline)`). Tests next to it.
- The signature check, the one OS call: a function from bytes, a signature and the keys to yes or
  no, over the Security framework, tested against a test key pair and a feed signed with it
  (good, one byte changed, the other key, the spare).
- `xtask release`'s steps as pure functions where they decide (the changelog entry, the refusals,
  the order of the publish), the programs it runs behind them.
- In `app`: the status bar line, the banner and the Settings row, against their drawings; the
  Homebrew detection and the bundle watcher, thin.

## Done when

A release build installed with Homebrew reads a newer signed `latest.txt`, says
`oyez 0.4 is out · update`; the click runs `brew upgrade --cask oyez` without quitting oyez or
cutting off an agent; the line becomes `oyez 0.4 installed · restart`; restart asks while an agent
works, then relaunches the new version, which shows its headline banner once, its link opening the
release's page on `oyez.sh`. A DMG install's *update* opens the latest release on GitHub. A feed with a bad
signature or a foreign link is refused and said; offline says nothing unless asked. Checked on a
clean Mac account.

## Open

- **The bundle identifier and the tap:** M6.1's calls 1 and 5, settled there.
- **The banner's type:** the app's JetBrains Mono, or the headline in Oyez Display. Decided on
  the drawing.
- **A release with several changes:** one headline, the one a user would feel most (suggested);
  the page has the rest.
- **Post-quantum** (David, 13 December 2026: not now). A quantum computer able to break P-256
  could forge the feed, which can only announce: its link is bound to `oyez.sh`, *update* to
  Homebrew and GitHub, and what installs stays Apple's to prove. The feed is ready for it: copies
  read line 2 and ignore any after, so a release can add a third line signed with ML-DSA (FIPS
  204; OpenSSL 3.5 signs it) that newer copies require, nothing broken. Looked at again once a
  year; it becomes worth it when macOS offers ML-DSA in a C API on the versions oyez supports, a
  small audited verifier exists, or the minimum macOS reaches 26 (CryptoKit's).
