//! Telling you of a new oyez (`docs/plans/app-updates.md`): the app's side of `core::updates`.
//! A release checks the signed feed 5 seconds after launch, then every hour, saying its version
//! once a UTC day so the site counts it, and **Check for updates** (the app menu, the palette)
//! checks now, uncounted; the status bar says what is out until oyez runs it, and its *update*
//! runs Homebrew or opens GitHub's release page. The signature is checked by the system (the
//! Security framework), so no cryptography of ours.

use std::path::Path;
use std::ptr;

use gpui::{
    App, Global, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    Window, WindowId, div, prelude::FluentBuilder, px,
};
use objc2_core_foundation::{CFData, CFDictionary, CFRetained, CFString};
use objc2_security::{
    SecKey, kSecAttrKeyClass, kSecAttrKeyClassPublic, kSecAttrKeyType, kSecAttrKeyTypeECSECPrimeRandom,
    kSecKeyAlgorithmECDSASignatureMessageX962SHA256,
};
use oyez_core::install;
use oyez_core::updates::{self as core, Checked, FEED_KEYS, Installed, Release, Update, Version};

use crate::theme::{colour, layout, text};

gpui::actions!(updates, [CheckForUpdates]);

/// The version running, as Cargo built it.
const RUNNING: &str = env!("CARGO_PKG_VERSION");

/// What the status bar says of updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// A newer release: `oyez 0.4 is out · update`.
    Out(Release),
    /// In the quiet tone, the answer to Check for updates (up to date, or not reached) or to an
    /// update Homebrew had nothing newer for. It fades.
    Answer(String),
    /// In the quiet tone: updating.
    Quiet(String),
    /// A newer oyez on disk once an update ended, however it ended: `oyez 0.4 installed · restart`.
    Installed(Version),
    /// *restart* clicked with something working it would stop: what, then `restart anyway?`.
    RestartAsks { to: Version, said: String },
}

/// What could not be done, in a notice beside the line, which stays as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Failed {
    /// A restart that could not start.
    Restart(String),
    /// An update that left the old oyez on disk, why, then *download*: the release's page, to do
    /// it by hand.
    Update(String),
}

/// How *update* goes.
#[derive(Clone, Debug, PartialEq, Eq)]
enum How {
    /// Homebrew runs this.
    Homebrew(String),
    /// oyez puts the release's DMG in place itself.
    Itself(core::Dmg),
}

/// How *update* goes for a copy that came as `came`, to `release`; `None` opens its page in the
/// browser, as for a feed from before it named its DMG.
fn how(came: Installed, release: &Release) -> Option<How> {
    match (came.update(), &release.dmg) {
        (Update::Run(brew), _) => Some(How::Homebrew(brew)),
        (Update::Itself, dmg) => dmg.clone().map(How::Itself),
    }
}

/// How *update* goes now: `None`, its page, until how this copy came is known.
fn how_now(state: &State, release: &Release) -> Option<How> {
    how(state.came?, release)
}

/// Where updates stand, for the status bar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct State {
    line: Option<Line>,
    /// The newest release found newer than the one running: said whenever nothing else is, until
    /// oyez runs it.
    out: Option<Release>,
    /// An update or a restart that failed, until the next is tried.
    failed: Option<Failed>,
    /// Homebrew is updating oyez: checks wait for it.
    updating: bool,
    /// The version Homebrew put on disk, for the next launch.
    installed: Option<Version>,
    /// How this copy came: known once looked at, off the UI thread.
    came: Option<Installed>,
    /// A check fetching the feed, and whether it was asked.
    checking: Option<bool>,
    /// Where the pointer is on a release out: what it brings shows while it is on either.
    pointer: Pointer,
    /// oyez is restarting: quitting, the new one opened once it is gone.
    restarting: bool,
    /// The UTC day this run's check of its own was answered: none again that day, even when its
    /// file could not be written.
    checked_on: Option<String>,
}

/// The check running ended, `asked` or of its own: what it found, and the UTC day it was counted,
/// which this run remembers. What the status bar says now.
fn ended(state: &mut State, asked: bool, (checked, day): (Checked, Option<String>)) -> Option<Line> {
    let asked = state.end_check(asked);
    if day.is_some() {
        state.checked_on = day;
    }
    after_check(state, checked, asked)
}

impl State {
    /// *update* clicked: whether to start it, which is not while one runs; one that failed before
    /// is forgotten.
    fn begin_update(&mut self) -> bool {
        let begun = !std::mem::replace(&mut self.updating, true);
        if begun {
            self.failed = None;
        }
        begun
    }

    /// *restart* clicked: whether to start it, which is not while one is on its way, so a double
    /// click opens one new oyez.
    fn begin_restart(&mut self) -> bool {
        let begun = !std::mem::replace(&mut self.restarting, true);
        if begun {
            self.failed = None;
        }
        begun
    }

    /// The restart could not start, `said` why: oyez stays, its *restart* still said, and it can
    /// be tried again.
    fn restart_failed(&mut self, said: String) {
        self.restarting = false;
        self.failed = Some(Failed::Restart(said));
    }
}

/// Whether the pointer is on a status bar's line (`is out · update`, `new in 0.4`) and on the
/// card above it, in the window it is in: one vault's window, the others' status bars as they
/// were. Updates keep one, what's new (`crate::whats_new`) another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pointer {
    window: Option<WindowId>,
    on_line: bool,
    on_card: bool,
}

/// What of a line the pointer can be on: the line, or its card above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Over {
    Line,
    Card,
}

impl Pointer {
    /// The pointer came onto `over` (`on`) or left it, in `window`: whether what shows changed.
    pub(crate) fn point(&mut self, window: WindowId, over: Over, on: bool) -> bool {
        let was = *self;
        if self.window != Some(window) {
            // A leave from a window it already left; or the pointer come into another.
            if !on {
                return false;
            }
            *self = Pointer { window: Some(window), ..Pointer::default() };
        }
        match over {
            Over::Line => self.on_line = on,
            Over::Card => self.on_card = on,
        }
        *self != was
    }

    /// Whether the card shows in `window`: the pointer on its line or on the card.
    pub(crate) fn shows(&self, window: WindowId) -> bool {
        self.window == Some(window) && (self.on_line || self.on_card)
    }
}

impl Global for State {}

impl State {
    /// A check asked to start (`asked` from the menu or palette): whether to fetch, which is not
    /// while one runs; that one then answers as asked.
    fn begin_check(&mut self, asked: bool) -> bool {
        match &mut self.checking {
            Some(running) => {
                *running |= asked;
                false
            }
            None => {
                self.checking = Some(asked);
                true
            }
        }
    }

    /// The check running ended: whether it was asked, by anyone meanwhile.
    fn end_check(&mut self, asked: bool) -> bool {
        self.checking.take().unwrap_or(false) || asked
    }

    /// The status bar says `line`, and the release out when nothing: a release said is kept, so
    /// once found it comes back whenever what is said over it goes. A line that changed forgets
    /// where the pointer was, as what it was on is gone.
    fn say(&mut self, line: Option<Line>) {
        if let Some(Line::Out(release)) = &line {
            self.out = Some(release.clone());
        }
        let line = line.or_else(|| self.out.clone().map(Line::Out));
        if self.line != line {
            self.pointer = Pointer::default();
        }
        self.line = line;
    }

    /// The pointer came onto `over` (`on`) or left it, in `window`: whether what shows changed.
    fn point(&mut self, window: WindowId, over: Over, on: bool) -> bool {
        self.pointer.point(window, over, on)
    }

    /// The release out whose card shows in `window`: the pointer on its line or on the card.
    fn card(&self, window: WindowId) -> Option<&Release> {
        let Some(Line::Out(release)) = &self.line else { return None };
        self.pointer.shows(window).then_some(release)
    }
}

/// What the status bar says once a check found `checked`: the line as it stands while an update
/// runs or once one is installed (a check cannot undo them); a release newer than any found, and
/// than one installed, is out from now on; with one out, nothing else a check finds is said, so
/// it stays until oyez runs it; else what the check says, and a check of its own that has
/// nothing to say leaves the line as it was.
fn after_check(state: &mut State, checked: Checked, asked: bool) -> Option<Line> {
    let newer = |than: Option<Version>, release: &Release| than.is_none_or(|there| release.version > there);
    let found_before = state.out.as_ref().map(|out| out.version);
    let as_it_stands = state.updating || state.installed.is_some() || state.out.is_some();
    match checked {
        Checked::Out(release) if newer(state.installed, &release) && newer(found_before, &release) => {
            state.out = Some(release.clone());
            if state.updating { state.line.clone() } else { Some(Line::Out(release)) }
        }
        _ if as_it_stands => state.line.clone(),
        Checked::UpToDate | Checked::Refused(_) if !asked => None,
        _ => checked.said(asked).map(Line::Answer).or_else(|| state.line.clone()),
    }
}

/// What the status bar says once an update to `to` ran, from the version `there` on disk: as long
/// as the new oyez is there, it says so, whatever else Homebrew `ran` into (David, 31 December
/// 2026: `pkgconf` rebuilt in the same `brew upgrade` failing on old Command Line Tools); else the
/// release still out, why it failed in its notice beside it.
fn after_update(state: &mut State, to: Version, ran: Result<(), String>, there: Option<Version>) -> Option<Line> {
    state.updating = false;
    match (ran, there) {
        (_, Some(there)) if there >= to => {
            state.installed = Some(there);
            Some(Line::Installed(there))
        }
        (Ok(()), _) => Some(Line::Answer(core::not_yet_said(to))),
        (Err(why), _) => {
            state.failed = Some(Failed::Update(why));
            None
        }
    }
}

/// What *restart* to `to` does with `counts` working and waiting: `None` restarts at once, else
/// the line asking first.
fn on_restart(to: Version, counts: oyez_core::live::Counts) -> Option<Line> {
    (counts.working + counts.hooks > 0).then(|| Line::RestartAsks { to, said: core::restart_asks_said(counts) })
}

/// Starts: looks how this copy came and, in a release, checks 5 seconds after launch, then every
/// hour, counted once a UTC day (`core::due`). **Check for updates** checks now, in any build.
pub fn start(cx: &mut App) {
    cx.set_global(State::default());
    cx.on_action(|_: &CheckForUpdates, cx| check(true, cx));
    if let (true, Some(how)) = (cfg!(debug_assertions), std::env::var("OYEZ_SHOW_UPDATE").ok()) {
        let running = Version::parse(RUNNING).unwrap_or(Version { major: 0, minor: 0, patch: 0 });
        set_line(Some(Line::Out(pretend(running, &how))), cx);
    }
    let looking = cx.background_executor().spawn(async { came_here() });
    cx.spawn(async move |cx| {
        let came = looking.await;
        cx.update(|cx| cx.global_mut::<State>().came = Some(came));
    })
    .detach();
    if !is_release() {
        return;
    }
    // What an earlier check found out, said at once, the switch on or off: it asks nothing.
    if let Some(running) = Version::parse(RUNNING) {
        let reading = cx
            .background_executor()
            .spawn(async move { std::env::home_dir().and_then(|home| kept_release(&home, running, verifies)) });
        cx.spawn(async move |cx| {
            let Some(release) = reading.await else { return };
            cx.update(|cx| {
                let line = after_check(cx.global_mut::<State>(), Checked::Out(release), false);
                set_line(line, cx);
            });
        })
        .detach();
    }
    cx.spawn(async move |cx| {
        let mut wait = core::CHECK_AFTER_LAUNCH;
        loop {
            cx.background_executor().timer(wait).await;
            // Settings › General's switch, as it stands at each look: off, only asking checks.
            cx.update(|cx| {
                if crate::prefs::general(cx).check_updates {
                    check(false, cx);
                }
            });
            wait = core::CHECK_AGAIN;
        }
    })
    .detach();
}

/// How this copy came, looked at on disk (off the UI thread).
fn came_here() -> Installed {
    // A development build can update as a download without Homebrew would, to try it.
    let asked = std::env::var("OYEZ_UPDATE_AS").ok().filter(|_| cfg!(debug_assertions));
    came_as(core::installed(|path| path.exists()), asked.as_deref())
}

/// How a copy came, as a development build run with `OYEZ_UPDATE_AS=itself` takes it: a download
/// on a Mac without Homebrew, so oyez puts the release in place itself, wherever it runs.
fn came_as(found: Installed, asked: Option<&str>) -> Installed {
    match asked {
        Some("itself") => Installed::Download { brew: None },
        _ => found,
    }
}

/// A release out, for a development build run with `OYEZ_SHOW_UPDATE` (David, 13 December 2026:
/// the card seen before any feed is newer): `1`, the two releases `oyez-update-hover` draws;
/// `many`, the feed's twenty earlier ones and older beyond; `real`, a release out with its DMG
/// (`TRY_WITH`), to update to for real (David, 14 December 2026: "I'd like to try it first").
fn pretend(running: Version, how: &str) -> Release {
    if how == "real" {
        let (version, sha256) = core::TRY_WITH;
        let version = Version::parse(version).unwrap_or(running);
        let notes = format!("{}{version}", core::NOTES);
        let headline = "The release out, to update to for real".into();
        let dmg = Some(core::Dmg::of(&version.to_string(), sha256));
        return Release { version, headline, notes, earlier: vec![], dmg };
    }
    let minor = |ahead: u32| Version { minor: running.minor + ahead, patch: 0, ..running };
    let (latest, earlier) = match how {
        "many" => {
            let earlier = (1..=core::EARLIER as u32).rev().map(|ahead| core::Earlier {
                version: minor(ahead),
                headline: format!("What {} brings", minor(ahead)),
            });
            (minor(core::EARLIER as u32 + 1), earlier.collect())
        }
        _ => {
            let earlier = vec![core::Earlier { version: minor(1), headline: "Reorder your boards".into() }];
            (minor(2), earlier)
        }
    };
    Release {
        version: latest,
        headline: "Agents keep working when the app quits, a clearer Agents settings page, and every board opens \
                   where you left it, its card still selected"
            .into(),
        notes: format!("{}{latest}", core::NOTES),
        earlier,
        dmg: None,
    }
}

/// Checks now, as Check for updates does: Settings › General's *check now*.
pub fn check_now(cx: &mut App) {
    check(true, cx);
}

/// How this copy came, once looked at: Settings › General says how it updates.
pub fn came(cx: &App) -> Option<Installed> {
    cx.try_global::<State>().and_then(|state| state.came)
}

/// The version running, as Settings › General says it.
pub fn running() -> &'static str {
    RUNNING
}

/// Whether this is a release, the only build that checks on its own.
fn is_release() -> bool {
    use objc2_foundation::NSBundle;
    NSBundle::mainBundle().bundleIdentifier().is_some_and(|id| id.to_string() == core::RELEASE_IDENTIFIER)
}

/// Fetches the feed off the UI thread and says what it found; `asked` from the menu or palette.
fn check(asked: bool, cx: &mut App) {
    let Some(running) = Version::parse(RUNNING) else { return };
    if !cx.global_mut::<State>().begin_check(asked) {
        return;
    }
    let remembered = cx.global::<State>().checked_on.clone();
    let fetching = cx.background_executor().spawn(async move { fetched(asked, running, remembered) });
    cx.spawn(async move |cx| {
        let found = fetching.await;
        cx.update(|cx| {
            let line = ended(cx.global_mut::<State>(), asked, found);
            set_line(line, cx);
        });
    })
    .detach();
}

/// A check, off the UI thread (`core::day_check`), this Mac's day of the last one counted read:
/// what it found, and that day when it was counted (`kept`).
fn fetched(asked: bool, running: Version, remembered: Option<String>) -> (Checked, Option<String>) {
    let home = std::env::home_dir();
    fetched_at(asked, running, remembered, home.as_deref(), &oyez_core::date::utc_today())
}

/// `fetched`, with the `home` oyez's folder is in and `today` given.
fn fetched_at(
    asked: bool,
    running: Version,
    remembered: Option<String>,
    home: Option<&Path>,
    today: &str,
) -> (Checked, Option<String>) {
    let on_disk = home.and_then(|home| core::last_checked(&core::checked_file(home)));
    let remembered = [remembered.as_deref(), on_disk.as_deref()];
    let found = core::day_check(asked, running, today, &remembered, core::fetch, verifies);
    kept(found, home, today)
}

/// What a check `found`, kept in oyez's folder under `home`: the feed that verified, for the next
/// launch, and `today` once counted. What it found, and the day when counted.
fn kept(found: core::Found, home: Option<&Path>, today: &str) -> (Checked, Option<String>) {
    // A file not written is nothing yours to do: this run remembers the day, and the next launch
    // counts once more, or waits for the feed to say what is out.
    if let Some(home) = home {
        if let Some(feed) = &found.feed {
            let _ = core::keep_feed(&core::feed_file(home), feed);
        }
        if found.counted {
            let _ = core::checked_on(&core::checked_file(home), today);
        }
    }
    (found.checked, found.counted.then(|| today.to_string()))
}

/// The release out that the feed kept under `home` says, once `verifies` passes it again: said
/// at launch, before any check, offline too. `None` for none kept, one oyez runs, or one changed.
fn kept_release(home: &Path, running: Version, verifies: impl Fn(&[u8], &[u8]) -> bool) -> Option<Release> {
    let feed = core::kept_feed(&core::feed_file(home))?;
    match core::checked(running, Ok(feed), verifies) {
        Checked::Out(release) => Some(release),
        _ => None,
    }
}

fn set_line(line: Option<Line>, cx: &mut App) {
    match &line {
        Some(Line::Answer(_)) => fade(line.clone(), None, cx),
        Some(Line::RestartAsks { to, .. }) => fade(line.clone(), Some(Line::Installed(*to)), cx),
        _ => {}
    }
    cx.global_mut::<State>().say(line);
    cx.refresh_windows();
}

/// An answer, or a restart asking, goes once seen for as long as every note said for a moment
/// (you just asked, so it is seen), unless something else was said meanwhile; `then` is said in
/// its place, and the release out when `then` is none.
fn fade(said: Option<Line>, then: Option<Line>, cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(crate::theme::motion::NOTE_SAID).await;
        cx.update(|cx| {
            if cx.global::<State>().line == said {
                set_line(then, cx);
            }
        });
    })
    .detach();
}

/// *update*: Homebrew, or oyez putting the release in place itself, off the UI thread and said
/// as it goes; a failure offers the release's page. A feed naming no DMG opens that page.
fn update(release: &Release, cx: &mut App) {
    let to = release.version;
    let Some(how) = how_now(cx.global::<State>(), release) else {
        cx.open_url(core::LATEST);
        return;
    };
    if !cx.global_mut::<State>().begin_update() {
        return;
    }
    set_line(Some(Line::Quiet(core::updating_said(to))), cx);
    let updating = cx.background_executor().spawn(async move {
        let updated = match how {
            How::Homebrew(brew) => core::upgrade(&oyez_core::machine::login_shell(), &brew),
            How::Itself(dmg) => itself(&dmg, to),
        };
        // What is on disk decides, however it ended; a download Homebrew took is Homebrew's
        // from now on: Settings says so.
        (updated, on_disk(), came_here())
    });
    cx.spawn(async move |cx| {
        let (ran, there, came): (Result<(), String>, Option<Version>, Installed) = updating.await;
        cx.update(|cx| {
            let state = cx.global_mut::<State>();
            state.came = Some(came);
            let line = after_update(state, to, ran, there);
            set_line(line, cx);
        });
    })
    .detach();
}

/// oyez puts the release's `dmg` in place of the copy running, when it can (`core::install`).
fn itself(dmg: &core::Dmg, to: Version) -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|e| oyez_core::say!("oyez could not update itself: it could not tell where it is ({e})."))?;
    let app = core::bundle_of(&exe).ok_or_else(|| {
        oyez_core::say!("oyez could not update itself: it does not run from an app. Download the update by hand.")
    })?;
    if let Some(blocked) = install::blocked(app, install::writable) {
        return Err(blocked.said());
    }
    let home = std::env::home_dir().ok_or_else(|| {
        oyez_core::say!("oyez could not update itself: this Mac gives no home folder to download it to.")
    })?;
    install::update(dmg, to, app, &home.join("Library/Caches/oyez/updates"))
}

/// *restart*: oyez quits and opens again from its bundle, the new version; with something
/// working that quitting would stop, the line asks first.
fn restart(to: Version, cx: &mut App) {
    match on_restart(to, crate::quitting::everything(cx).counts()) {
        Some(asks) => set_line(Some(asks), cx),
        None => restart_now(cx),
    }
}

/// Quits, the new oyez opened once this one is gone; what stops it is said, and it stays.
fn restart_now(cx: &mut App) {
    if !cx.global_mut::<State>().begin_restart() {
        return;
    }
    let reopening = cx.background_executor().spawn(async { reopen_when_gone() });
    cx.spawn(async move |cx| {
        let reopening = reopening.await;
        cx.update(|cx| match reopening {
            Ok(()) => crate::away::leave(crate::away::Leave::Quit, cx),
            Err(why) => {
                let said = oyez_core::say!("oyez could not open again ({why}): quit it, then open it yourself.");
                cx.global_mut::<State>().restart_failed(said);
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

/// Has the system open this app's bundle again once this process is gone (`open -n`: a new one,
/// never this one on its way out).
fn reopen_when_gone() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let app = core::bundle_of(&exe).ok_or_else(|| oyez_core::say!("it does not run from an app"))?;
    let app = app.to_string_lossy().into_owned();
    let mut waiting = core::when_gone(&["/usr/bin/open", "-n", &app]).map_err(|e| e.to_string())?;
    // Held until oyez exits: the system closing it is what opens the new one.
    std::mem::forget(waiting.stdin.take());
    Ok(())
}

/// The version of the bundle this app runs from, as it is on disk now.
fn on_disk() -> Option<Version> {
    let exe = std::env::current_exe().ok()?;
    let plist = exe.parent()?.parent()?.join("Info.plist");
    core::bundle_version(&std::fs::read_to_string(Path::new(&plist)).ok()?)
}

/// An update that failed, as a notice: why, then Download (the release's page, to do it by hand),
/// and what a tool printed behind Copy output.
pub fn failed_notice(cx: &App) -> Option<crate::notices::Notice> {
    let (said, download) = match cx.try_global::<State>()?.failed.clone()? {
        Failed::Restart(said) => (said, false),
        Failed::Update(said) => (said, true),
    };
    let notice = crate::notices::Notice::new("update-failed", oyez_core::words::Trouble::read(&said));
    let act: crate::trouble::Act = std::rc::Rc::new(|_, cx| cx.open_url(core::LATEST));
    Some(if download { notice.action(crate::trouble::Action::new("Download", act)) } else { notice })
}

/// The status bar's line of updates in the quiet tone, at its right, when there is one; a release
/// out has its *update*, in blue, and under the pointer what it brings (`oyez-update-hover`).
pub fn quiet_element(window: &Window, cx: &App) -> Option<gpui::AnyElement> {
    let state = cx.try_global::<State>()?;
    let said = div().debug_selector(|| "update-said".into()).text_color(colour::TEXT_SECONDARY);
    let release = match state.line.clone()? {
        Line::Quiet(words) | Line::Answer(words) => return Some(said.child(words).into_any_element()),
        Line::Installed(to) => {
            let restart = you_link("update-restart", "restart").on_click(move |_, _, cx| restart(to, cx));
            return Some(fact_then(said.child(core::installed_said(to)), restart));
        }
        Line::RestartAsks { said: what, .. } => {
            let anyway = link("update-restart-anyway", "restart anyway?", colour::FAILED);
            return Some(fact_then(said.child(what), anyway.on_click(|_, _, cx| restart_now(cx))));
        }
        Line::Out(release) => release,
    };
    let card = state.card(window.window_handle().window_id()).and_then(|release| brings_card(release, window));
    let to = release.version;
    let words = core::out_said(to);
    let element = div()
        .id("update-out")
        .relative()
        .flex()
        .items_center()
        .gap(px(layout::STATUS_BAR_GAP))
        .px(px(layout::UPDATE_LINE_PAD))
        .rounded(px(layout::RADIUS))
        .when(card.is_some(), |line| line.bg(colour::HOVER))
        .on_hover(|on: &bool, window, cx| point(window, Over::Line, *on, cx))
        .child(said.child(words))
        .child(div().text_color(colour::QUIET).child("\u{b7}"))
        .child(you_link("update-oyez", "update").on_click(move |_, _, cx| update(&release, cx)))
        .children(card.map(above));
    Some(element.into_any_element())
}

/// A card over the status bar's line it belongs to: above it, its right edge a little past the
/// line's.
pub(crate) fn above(card: gpui::AnyElement) -> gpui::AnyElement {
    let corner = gpui::anchored().anchor(gpui::Anchor::BottomRight).snap_to_window_with_margin(px(layout::MENU_BELOW));
    div()
        .absolute()
        .top_0()
        .right(px(-layout::UPDATE_CARD_RIGHT))
        .child(gpui::deferred(corner.child(card)).with_priority(1))
        .into_any_element()
}

/// What the status bar's right says, then what to do of it, after a middle dot.
fn fact_then(said: gpui::Div, action: gpui::Stateful<gpui::Div>) -> gpui::AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(layout::STATUS_BAR_GAP))
        .child(said)
        .child(div().text_color(colour::QUIET).child("\u{b7}"))
        .child(action)
        .into_any_element()
}

/// A word of the status bar's line to click, in `tone`.
fn link(id: &'static str, words: &'static str, tone: gpui::Rgba) -> gpui::Stateful<gpui::Div> {
    div().id(id).debug_selector(move || id.into()).cursor_pointer().text_color(tone).child(words)
}

/// A word of the status bar's line you act on: blue, lighter under the pointer.
fn you_link(id: &'static str, words: &'static str) -> gpui::Stateful<gpui::Div> {
    link(id, words, colour::YOU).hover(|link| link.text_color(colour::YOU_HOVER))
}

/// The pointer came onto `over` or left it, in `window`: redrawn when what shows changed.
fn point(window: &Window, over: Over, on: bool, cx: &mut App) {
    if cx.global_mut::<State>().point(window.window_handle().window_id(), over, on) {
        cx.refresh_windows();
    }
}

/// What `release` brings to this copy: `new since your <running>`, then each release above it,
/// newest first, a link to its notes; `earlier releases` when there are more than the feed lists.
fn brings_card(release: &Release, window: &Window) -> Option<gpui::AnyElement> {
    let running = Version::parse(RUNNING)?;
    let brings = core::brings(running, release);
    let over = |window: &mut Window, on: bool, cx: &mut App| point(window, Over::Card, on, cx);
    let chose = |cx: &mut App| cx.global_mut::<State>().pointer = Pointer::default();
    Some(releases_card("update", core::since_said(running), brings, over, chose, window))
}

/// A card of releases (`oyez-update-hover`, `oyez-whats-new`): `heading`, then a row for each,
/// its version in grey, its headline and `↗`, a link to its notes; `earlier releases` when there
/// are more. Its elements are `<prefix>-card` and `<prefix>-brings-<version>`; the pointer onto
/// it and off it is told to `over`, and a row clicked to `chose` before its notes open.
pub(crate) fn releases_card(
    prefix: &'static str,
    heading: String,
    brings: core::Brings,
    over: fn(&mut Window, bool, &mut App),
    chose: fn(&mut App),
    window: &Window,
) -> gpui::AnyElement {
    let row = move |selector: String, notes: String| {
        let shown = selector.clone();
        div()
            .id(SharedString::from(selector))
            .debug_selector(move || shown)
            .flex()
            .items_baseline()
            .gap(px(layout::UPDATE_ROW_GAP))
            .py(px(layout::MENU_ITEM_PAD.0))
            .px(px(layout::MENU_ITEM_PAD.1))
            .rounded(px(layout::RADIUS))
            .cursor_pointer()
            .hover(|row| row.bg(colour::HOVER))
            .on_click(move |_, _, cx| {
                chose(cx);
                cx.refresh_windows();
                cx.open_url(&notes);
            })
    };
    let arrow =
        || div().flex_none().ml_auto().text_size(px(text::META)).text_color(colour::TEXT_SECONDARY).child("\u{2197}");
    let rows = brings.rows.into_iter().map(|brought| {
        row(format!("{prefix}-brings-{}", brought.version), brought.notes)
            .child(div().flex_none().text_color(colour::TEXT_SECONDARY).child(brought.version.to_string()))
            .child(div().flex_1().min_w_0().child(brought.headline))
            .child(arrow())
    });
    let more = brings.more.then(|| {
        row(format!("{prefix}-brings-earlier"), core::NOTES.into())
            .child(div().flex_1().text_color(colour::TEXT_SECONDARY).child("earlier releases"))
            .child(arrow())
    });
    let (top, sides, bottom) = layout::UPDATE_SINCE_PAD;
    let since = div()
        .pt(px(top))
        .px(px(sides))
        .pb(px(bottom))
        .text_size(px(text::META))
        .text_color(colour::TEXT_SECONDARY)
        .child(heading);
    // As tall as the window has room for above the status bar; the rest scrolls.
    let room = window.viewport_size().height
        - px(layout::TITLE_BAR_HEIGHT + layout::STATUS_BAR_HEIGHT + layout::MENU_BELOW * 2.0);
    // A menu's panel, drawn without its shadow.
    let list = SharedString::from(format!("{prefix}-brings"));
    let panel = crate::menu::surface(layout::UPDATE_CARD_WIDTH)
        .max_h(room)
        .child(since)
        .child(div().id(list).flex().flex_col().min_h_0().overflow_y_scroll().children(rows).children(more));
    // Its reach down to the line, so the pointer goes from one to the other without leaving both;
    // it takes the pointer over what is under it, the card's own rows still under it.
    let card = format!("{prefix}-card");
    div()
        .id(SharedString::from(card.clone()))
        .debug_selector(move || card)
        .occlude()
        .on_hover(move |on: &bool, window, cx| over(window, *on, cx))
        .pb(px(layout::STATUS_BAR_PAD.0 + layout::MENU_BELOW))
        .child(panel)
        .into_any_element()
}

/// Says `line` in the status bar, as a check or an update would: for tests of the window.
#[cfg(test)]
pub fn say(line: Line, cx: &mut App) {
    cx.set_global(State::default());
    cx.global_mut::<State>().say(Some(line));
    cx.refresh_windows();
}

/// An update that failed, `said` why, beside the line as it stands: for tests of the window.
#[cfg(test)]
pub fn update_failed(said: &str, cx: &mut App) {
    cx.default_global::<State>().failed = Some(Failed::Update(said.into()));
    cx.refresh_windows();
}

/// A restart that could not start, `said` why: for tests of the window.
#[cfg(test)]
pub fn restart_failed(said: &str, cx: &mut App) {
    cx.default_global::<State>().restart_failed(said.into());
    cx.refresh_windows();
}

/// Whether `signature` (ECDSA P-256 over SHA-256, X9.62 DER) is of `line`'s bytes by one of the
/// feed's keys: what `core::updates::read` asks before it reads anything.
pub fn verifies(line: &[u8], signature: &[u8]) -> bool {
    verifies_with(FEED_KEYS, line, signature)
}

/// As `verifies`, with `keys` (uncompressed P-256 points, base64) in place of the app's own.
fn verifies_with(keys: &[&str], line: &[u8], signature: &[u8]) -> bool {
    let (line, signature) = (CFData::from_bytes(line), CFData::from_bytes(signature));
    keys.iter().filter_map(|key| public_key(key)).any(|key| {
        // SAFETY: the algorithm is the system's own constant, and a null error pointer asks for
        // no error object: a signature that does not verify is only `false`.
        unsafe {
            key.verify_signature(kSecKeyAlgorithmECDSASignatureMessageX962SHA256, &line, &signature, ptr::null_mut())
        }
    })
}

/// A feed key as the system holds it; `None` when it is not one.
fn public_key(key: &str) -> Option<CFRetained<SecKey>> {
    let point = oyez_core::base64::decode(key.as_bytes())?;
    // SAFETY: the attribute keys and values are the system's own `CFString` constants, as
    // `SecKeyCreateWithData` asks, and a null error pointer asks for no error object.
    unsafe {
        let attributes = CFDictionary::<CFString, CFString>::from_slices(
            &[kSecAttrKeyType, kSecAttrKeyClass],
            &[kSecAttrKeyTypeECSECPrimeRandom, kSecAttrKeyClassPublic],
        );
        SecKey::with_data(&CFData::from_bytes(&point), attributes.as_opaque(), ptr::null_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_on_disk_decides_whatever_homebrew_ended_in() {
        let v = |said: &str| Version::parse(said).unwrap();
        let why = || Err("Homebrew could not update oyez.".to_string());
        let ended = |ran: Result<(), String>, there: Option<&str>| {
            let mut state = State::default();
            let line = after_update(&mut state, v("0.5.0"), ran, there.map(v));
            (line, state.failed)
        };
        let failed = Some(Failed::Update("Homebrew could not update oyez.".into()));
        assert_eq!(ended(Ok(()), Some("0.5.0")), (Some(Line::Installed(v("0.5.0"))), None));
        assert_eq!(ended(why(), Some("0.5.0")), (Some(Line::Installed(v("0.5.0"))), None), "its other trouble");
        assert_eq!(ended(why(), Some("0.5.1")), (Some(Line::Installed(v("0.5.1"))), None), "or newer");
        assert_eq!(ended(why(), Some("0.4.0")), (None, failed.clone()));
        assert_eq!(ended(why(), None), (None, failed), "not read");
        let not_yet = Some(Line::Answer(core::not_yet_said(v("0.5.0"))));
        assert_eq!(ended(Ok(()), Some("0.4.0")), (not_yet.clone(), None), "Homebrew had nothing newer");
        assert_eq!(ended(Ok(()), None), (not_yet, None));
    }

    #[gpui::test]
    fn an_answer_goes_after_a_moment_and_a_restart_asking_gives_way_to_restart(cx: &mut gpui::TestAppContext) {
        let line = |cx: &mut gpui::TestAppContext| cx.update(|cx| cx.global::<State>().line.clone());
        cx.update(|cx| {
            cx.set_global(State::default());
            set_line(Some(Line::Answer("oyez is up to date".into())), cx);
        });
        cx.executor().advance_clock(crate::theme::motion::NOTE_SAID);
        cx.run_until_parked();
        assert_eq!(line(cx), None, "said for as long as every note said for a moment");
        let to = Version::parse("0.4.0").unwrap();
        cx.update(|cx| set_line(Some(Line::RestartAsks { to, said: "2 agents working".into() }), cx));
        cx.executor().advance_clock(crate::theme::motion::NOTE_SAID);
        cx.run_until_parked();
        assert_eq!(line(cx), Some(Line::Installed(to)));
    }

    #[gpui::test]
    fn a_release_out_comes_back_once_whatever_was_said_over_it_goes(cx: &mut gpui::TestAppContext) {
        let line = |cx: &mut gpui::TestAppContext| cx.update(|cx| cx.global::<State>().line.clone());
        cx.update(|cx| {
            cx.set_global(State::default());
            set_line(Some(Line::Out(release("0.4.0"))), cx);
            set_line(Some(Line::Answer(core::not_yet_said(Version::parse("0.4.0").unwrap()))), cx);
        });
        cx.executor().advance_clock(crate::theme::motion::NOTE_SAID);
        cx.run_until_parked();
        assert_eq!(line(cx), Some(Line::Out(release("0.4.0"))), "never faded away with it");
        cx.update(|cx| set_line(None, cx));
        assert_eq!(line(cx), Some(Line::Out(release("0.4.0"))), "until oyez runs it");
    }

    // Two keys made for these tests alone, their private halves thrown away once they had signed
    // `LINE`: never the feed's.
    const A: &str = "BOFNd4EzgJLsY/Jl2K8K1XwmYOuOhoNjae4WaYMPi8h7U2IlvJOooQmj1Rmv/FOUH3THKACTnji9bXYCySkj5jc=";
    const B: &str = "BOWW5SHf/dGg69+JyUHxz4uC+uBG5ajKmnXvHV1tM2/P/f8ncyWoMlo7//w2AgQjmjAWvvIy+5Eu1efJJU0HvRs=";
    const LINE: &str =
        r#"{"version":"0.4.0","headline":"Reorder kanban boards","notes":"https://oyez.sh/releases/0.4.0"}"#;
    const SIGNED_BY_A: &str =
        "MEQCIET50JyNwZobzOYX46mNRIgW1t5sk7jlp9Zk2+LFmqKuAiBhWDy/Hm5ok35bS/dv/MZn/H1Q2JOniMo2u3zLrJt4dw==";
    const SIGNED_BY_B: &str =
        "MEUCIBqEn8MCdz260ms5TN9Mc52umFjagpS2A8dJEc6IAYDGAiEA5fTiEqQnFZ63Qx6NMEtNTv3QTRm2QQOjs3cugKSZwDk=";

    fn bytes(base64: &str) -> Vec<u8> {
        oyez_core::base64::decode(base64.as_bytes()).unwrap()
    }

    #[test]
    fn a_line_signed_by_a_key_of_the_app_verifies_the_main_or_the_spare() {
        assert!(verifies_with(&[A, B], LINE.as_bytes(), &bytes(SIGNED_BY_A)));
        assert!(verifies_with(&[A, B], LINE.as_bytes(), &bytes(SIGNED_BY_B)), "the spare");
    }

    #[test]
    fn a_line_changed_or_signed_by_another_key_does_not() {
        let changed = LINE.replace("0.4.0", "9.9.9");
        assert!(!verifies_with(&[A, B], changed.as_bytes(), &bytes(SIGNED_BY_A)), "one change");
        assert!(!verifies_with(&[A], LINE.as_bytes(), &bytes(SIGNED_BY_B)), "a key the app does not hold");
        assert!(!verifies_with(&[], LINE.as_bytes(), &bytes(SIGNED_BY_A)), "no key");
    }

    #[test]
    fn what_is_not_a_signature_or_a_key_does_not_and_never_panics() {
        assert!(!verifies_with(&[A], LINE.as_bytes(), b""));
        assert!(!verifies_with(&[A], LINE.as_bytes(), b"not a signature"));
        assert!(!verifies_with(&["not*base64", "AAAA"], LINE.as_bytes(), &bytes(SIGNED_BY_A)));
    }

    /// A check that found `checked`, `counted` or not, with the feed it read when one verified.
    fn found(checked: Checked, counted: bool, feed: Option<&str>) -> core::Found {
        core::Found { checked, counted, feed: feed.map(str::to_string) }
    }

    #[test]
    fn a_check_keeps_the_feed_that_verified_and_the_day_only_when_counted() {
        let home = crate::test_support::TempDir::new();
        let signed = format!("{LINE}\n{SIGNED_BY_A}\n");
        let today = "2026-12-31";
        let (checked, day) = kept(found(Checked::UpToDate, false, Some(&signed)), Some(&home.0), today);
        assert_eq!((checked, day), (Checked::UpToDate, None), "uncounted: the day as it was");
        assert_eq!(core::kept_feed(&core::feed_file(&home.0)), Some(signed.clone()), "kept");
        assert_eq!(core::last_checked(&core::checked_file(&home.0)), None);
        let offline = Checked::Unreachable("offline".into());
        kept(found(offline, false, None), Some(&home.0), today);
        assert_eq!(core::kept_feed(&core::feed_file(&home.0)), Some(signed), "offline later, still kept");
        let (_, day) = kept(found(Checked::UpToDate, true, None), Some(&home.0), today);
        assert_eq!(day.as_deref(), Some(today), "counted: this run remembers the day");
        assert_eq!(core::last_checked(&core::checked_file(&home.0)).as_deref(), Some(today), "and its file");
    }

    #[test]
    fn the_feed_kept_says_its_release_at_launch_once_verified_again() {
        let home = crate::test_support::TempDir::new();
        let file = core::feed_file(&home.0);
        let ours = |line: &[u8], signature: &[u8]| verifies_with(&[A, B], line, signature);
        let running = |version| Version::parse(version).unwrap();
        assert_eq!(kept_release(&home.0, running("0.3.0"), ours), None, "none kept yet");
        core::keep_feed(&file, &format!("{LINE}\n{SIGNED_BY_A}\n")).unwrap();
        assert_eq!(kept_release(&home.0, running("0.3.0"), ours), Some(release("0.4.0")), "said at once");
        assert_eq!(kept_release(&home.0, running("0.4.0"), ours), None, "once oyez runs it, nothing");
        let changed = LINE.replace("0.4.0", "9.9.9");
        core::keep_feed(&file, &format!("{changed}\n{SIGNED_BY_A}\n")).unwrap();
        assert_eq!(kept_release(&home.0, running("0.3.0"), ours), None, "changed on disk: ignored");
    }

    #[test]
    fn the_feeds_own_keys_are_ones_the_system_takes() {
        // Not a signature of theirs (their private halves are not here): the system reads each
        // as a P-256 public key, so a feed they signed can verify.
        for key in FEED_KEYS {
            assert!(public_key(key).is_some(), "{key}");
        }
    }

    fn release(version: &str) -> Release {
        Release {
            version: Version::parse(version).unwrap(),
            headline: "Reorder kanban boards".into(),
            notes: "https://oyez.sh/releases/0.4.0".into(),
            earlier: vec![],
            dmg: None,
        }
    }

    #[test]
    fn a_check_says_what_it_found() {
        let idle = &mut State::default();
        let refused = after_check(idle, Checked::Refused(core::Refused::NotVerified), false);
        assert_eq!(refused, None, "ignored, nothing yours to do: said only when asked");
        let refused = after_check(idle, Checked::Refused(core::Refused::NotVerified), true);
        assert!(matches!(&refused, Some(Line::Answer(said)) if said.contains("did not verify")), "{refused:?}");
        let asked = after_check(idle, Checked::UpToDate, true);
        assert_eq!(asked, Some(Line::Answer("oyez is up to date".into())), "an answer, which fades");
        let offline = after_check(idle, Checked::Unreachable("Could not resolve host: oyez.sh".into()), true);
        assert_eq!(offline, Some(Line::Answer("oyez could not look for updates: this Mac seems offline.".into())));
        let out = after_check(idle, Checked::Out(release("0.4.0")), false);
        assert_eq!(out, Some(Line::Out(release("0.4.0"))));
    }

    #[test]
    fn a_check_of_its_own_with_nothing_to_say_leaves_the_line() {
        let mut idle = State { line: Some(Line::Quiet("updating oyez to 0.4".into())), ..State::default() };
        let left = after_check(&mut idle, Checked::Unreachable("offline".into()), false);
        assert_eq!(left, idle.line, "tried again later");
    }

    #[test]
    fn a_release_out_stays_said_whatever_a_check_finds_after_it() {
        let found = || Checked::Out(release("0.5.0"));
        let not_out = [
            Checked::UpToDate,
            Checked::Unreachable("Could not resolve host: oyez.sh".into()),
            Checked::Refused(core::Refused::NotVerified),
            Checked::Out(release("0.4.0")),
        ];
        for checked in not_out {
            for asked in [false, true] {
                let mut shown = State::default();
                let said = after_check(&mut shown, found(), false);
                shown.say(said);
                let said = after_check(&mut shown, checked.clone(), asked);
                shown.say(said);
                assert_eq!(shown.line, Some(Line::Out(release("0.5.0"))), "{checked:?}, asked {asked}");
            }
        }
        let mut shown = State::default();
        let said = after_check(&mut shown, found(), false);
        shown.say(said);
        let newer = after_check(&mut shown, Checked::Out(release("0.6.0")), false);
        assert_eq!(newer, Some(Line::Out(release("0.6.0"))), "a newer one still is");
    }

    #[test]
    fn an_update_that_failed_or_found_nothing_newer_leaves_its_release_said() {
        let to = Version::parse("0.4.0").unwrap();
        let updating = || {
            let mut state = State::default();
            state.say(Some(Line::Out(release("0.4.0"))));
            state.begin_update();
            state.say(Some(Line::Quiet(core::updating_said(to))));
            state
        };
        let mut failed = updating();
        let said = after_update(&mut failed, to, Err("Homebrew took more than 10 minutes.".into()), None);
        failed.say(said);
        assert_eq!(failed.line, Some(Line::Out(release("0.4.0"))), "update, to try again");
        assert_eq!(failed.failed, Some(Failed::Update("Homebrew took more than 10 minutes.".into())), "in a notice");
        assert!(failed.begin_update() && failed.failed.is_none(), "trying again forgets it");
        let mut not_yet = updating();
        let said = after_update(&mut not_yet, to, Ok(()), Version::parse("0.3.0"));
        assert_eq!(said, Some(Line::Answer(core::not_yet_said(to))), "an answer, which fades back to it");
        let mut done = updating();
        assert_eq!(after_update(&mut done, to, Ok(()), Some(to)), Some(Line::Installed(to)));
        assert_eq!(done.installed, Some(to));
    }

    #[test]
    fn a_restart_that_could_not_start_leaves_restart_said() {
        let to = Version::parse("0.4.0").unwrap();
        let mut state = State::default();
        state.say(Some(Line::Installed(to)));
        state.begin_restart();
        state.restart_failed("oyez could not open again (gone): quit it, then open it yourself.".into());
        assert_eq!(state.line, Some(Line::Installed(to)));
        assert!(matches!(state.failed, Some(Failed::Restart(_))), "in a notice");
        assert!(state.begin_restart() && state.failed.is_none());
    }

    const ONE: fn() -> WindowId = || WindowId::from(1);
    const TWO: fn() -> WindowId = || WindowId::from(2);

    #[test]
    fn what_a_release_brings_shows_while_the_pointer_is_on_its_line_or_its_card() {
        let mut state = State { line: Some(Line::Out(release("0.4.0"))), ..State::default() };
        assert_eq!(state.card(ONE()), None);
        assert!(state.point(ONE(), Over::Line, true));
        assert_eq!(state.card(ONE()), Some(&release("0.4.0")));
        state.point(ONE(), Over::Card, true);
        assert!(!state.point(ONE(), Over::Card, true), "no change, no redraw");
        state.point(ONE(), Over::Line, false);
        assert_eq!(state.card(ONE()), Some(&release("0.4.0")), "gone onto it");
        state.point(ONE(), Over::Card, false);
        assert_eq!(state.card(ONE()), None, "off both");
        state.point(ONE(), Over::Line, true);
        let quiet = State { line: Some(Line::Quiet("updating oyez to 0.4".into())), pointer: state.pointer, ..state };
        assert_eq!(quiet.card(ONE()), None, "only a release out has one");
    }

    #[test]
    fn what_a_release_brings_shows_only_in_the_window_the_pointer_is_in() {
        let mut state = State { line: Some(Line::Out(release("0.4.0"))), ..State::default() };
        state.point(ONE(), Over::Line, true);
        assert_eq!(state.card(TWO()), None, "another vault's window, its status bar as it was");
        state.point(TWO(), Over::Line, true);
        assert_eq!((state.card(ONE()), state.card(TWO()).is_some()), (None, true), "gone to the other");
        assert!(!state.point(ONE(), Over::Line, false), "the first window's leave, late, changes nothing");
        assert!(state.card(TWO()).is_some());
    }

    #[test]
    fn a_line_that_changes_forgets_where_the_pointer_was() {
        let mut state = State { line: Some(Line::Out(release("0.4.0"))), ..State::default() };
        state.point(ONE(), Over::Line, true);
        state.say(Some(Line::Out(release("0.4.0"))));
        assert!(state.card(ONE()).is_some(), "the same release found again stays shown");
        state.say(Some(Line::Quiet("updating oyez to 0.4".into())));
        state.say(Some(Line::Out(release("0.5.0"))));
        assert_eq!(state.card(ONE()), None, "not shown until the pointer comes to it");
    }

    #[test]
    fn a_development_build_can_show_a_release_out_as_the_mockup_draws_it() {
        let running = Version::parse("0.1.0").unwrap();
        let versions =
            |brings: &core::Brings| brings.rows.iter().map(|row| row.version.to_string()).collect::<Vec<_>>();
        let drawn = core::brings(running, &pretend(running, "1"));
        assert_eq!(versions(&drawn), ["0.3.0", "0.2.0"]);
        assert!(drawn.rows[0].headline.starts_with("Agents keep working when the app quits"));
        assert_eq!(drawn.rows[1].headline, "Reorder your boards");
        assert!(!drawn.more);
        let many = core::brings(running, &pretend(running, "many"));
        assert_eq!(many.rows.len(), core::EARLIER + 1);
        assert!(many.more, "ends with the earlier releases");
    }

    #[test]
    fn a_development_build_can_announce_the_real_release_its_dmg_named() {
        let real = pretend(Version::parse("0.1.1").unwrap(), "real");
        assert_eq!(real.version.to_string(), "0.1.1", "the release out, whatever runs");
        let dmg = real.dmg.expect("its DMG, to put in place");
        assert_eq!(dmg.url, "https://github.com/xd4v/oyez/releases/download/v0.1.1/oyez.dmg");
        assert_eq!(dmg.sha256, "b4859a3fe09f1faac56a6c9f8aa77a56362166f141a4a04ad34d6c8b8649feb5");
    }

    #[test]
    fn a_development_build_can_update_as_a_download_without_homebrew() {
        let brew = Installed::Download { brew: Some("/opt/homebrew/bin/brew") };
        assert_eq!(came_as(brew, Some("itself")), Installed::Download { brew: None });
        let cask = Installed::Homebrew { brew: "/opt/homebrew/bin/brew" };
        assert_eq!(came_as(cask, Some("itself")), Installed::Download { brew: None });
        assert_eq!(came_as(brew, None), brew, "as found");
        assert_eq!(came_as(brew, Some("other")), brew);
    }

    #[test]
    fn a_check_asked_while_one_runs_joins_it() {
        let mut state = State::default();
        assert!(state.begin_check(false), "the daily check starts");
        assert!(!state.begin_check(true), "asked meanwhile: no second fetch");
        assert!(state.end_check(false), "the one running answers as asked");
        assert!(state.begin_check(false), "and the next starts");
        assert!(!state.end_check(false));
    }

    #[test]
    fn a_check_answered_today_is_remembered_by_this_run() {
        let mut state = State::default();
        state.begin_check(false);
        let found = (Checked::UpToDate, Some("2026-12-28".to_string()));
        assert_eq!(ended(&mut state, false, found), None);
        assert_eq!(state.checked_on.as_deref(), Some("2026-12-28"));
        assert!(state.begin_check(false), "none running after it");
        let not_answered = (Checked::Out(release("0.4.0")), None);
        assert_eq!(ended(&mut state, false, not_answered), Some(Line::Out(release("0.4.0"))));
        assert_eq!(state.checked_on.as_deref(), Some("2026-12-28"), "one not answered changes nothing");
    }

    /// A copy as a release checks, against the live oyez.sh: its real fetch and signature, a day
    /// file of its own. Counts two checks on the site (two rows of the running version); asked:
    /// `cargo test -p oyez-app --bin oyez-app -- --ignored a_copy_checks_oyez_sh`.
    #[test]
    #[ignore = "asks oyez.sh, and counts two checks there"]
    fn a_copy_checks_oyez_sh_once_a_day_counted_and_check_for_updates_not() {
        let home = crate::test_support::TempDir::new();
        let file = core::checked_file(&home.0);
        let running = Version::parse(RUNNING).unwrap();
        let verified = |found: &Checked| matches!(found, Checked::UpToDate | Checked::Out(_));
        let (today, tomorrow) = ("2026-12-29", "2026-12-30");

        let (found, day) = fetched_at(false, running, None, Some(&home.0), today);
        assert!(verified(&found), "the live feed, verified with the app's keys: {found:?}");
        assert_eq!(day.as_deref(), Some(today), "counted, the day done");
        assert_eq!(core::last_checked(&file).as_deref(), Some(today), "kept on disk");

        assert!(core::kept_feed(&core::feed_file(&home.0)).is_some(), "the feed kept");

        let (found, day) = fetched_at(false, running, None, Some(&home.0), today);
        assert!(verified(&found), "again today: fetched all the same, {found:?}");
        assert_eq!(day, None, "uncounted, the day as it was");

        let (found, day) = fetched_at(true, running, None, Some(&home.0), today);
        assert!(verified(&found), "{found:?}");
        assert_eq!(day, None, "Check for updates: uncounted, the day as it was");

        let (found, day) = fetched_at(false, running, None, Some(&home.0), tomorrow);
        assert!(verified(&found), "{found:?}");
        assert_eq!(day.as_deref(), Some(tomorrow));
        assert_eq!(core::last_checked(&file).as_deref(), Some(tomorrow));
    }

    #[test]
    fn a_check_never_undoes_an_update_running_or_done() {
        let mut updating =
            State { line: Some(Line::Quiet("updating oyez to 0.4".into())), updating: true, ..State::default() };
        assert_eq!(after_check(&mut updating, Checked::Out(release("0.4.0")), true), updating.line);
        let mut installed = State {
            line: Some(Line::Installed(Version::parse("0.4.0").unwrap())),
            installed: Version::parse("0.4.0"),
            ..State::default()
        };
        assert_eq!(after_check(&mut installed, Checked::Out(release("0.4.0")), false), installed.line);
        assert_eq!(after_check(&mut installed, Checked::UpToDate, true), installed.line);
        let newer = after_check(&mut installed, Checked::Out(release("0.5.0")), false);
        assert_eq!(newer, Some(Line::Out(release("0.5.0"))), "a newer one still is");
    }

    #[test]
    fn restart_is_at_once_with_nothing_working_and_asks_first_with_something_working() {
        let to = Version::parse("0.4.0").unwrap();
        let counts = |working, waiting, hooks| oyez_core::live::Counts { working, waiting, hooks };
        assert_eq!(on_restart(to, counts(0, 2, 0)), None, "waiting, they come back waiting");
        assert_eq!(on_restart(to, counts(2, 1, 0)), Some(Line::RestartAsks { to, said: "2 agents working".into() }));
        assert_eq!(on_restart(to, counts(0, 0, 1)), Some(Line::RestartAsks { to, said: "1 hook running".into() }));
    }

    #[test]
    fn a_restart_clicked_twice_opens_one_new_oyez() {
        let mut state = State::default();
        assert!(state.begin_restart(), "the first click restarts");
        assert!(!state.begin_restart(), "a second before oyez quits does nothing");
        state.restart_failed("oyez could not open again".into());
        assert!(state.begin_restart(), "one that could not start can be tried again");
    }

    fn with_dmg(version: &str) -> Release {
        let sha256 = "b4859a3fe09f1faac56a6c9f8aa77a56362166f141a4a04ad34d6c8b8649feb5".into();
        let url = format!("https://github.com/xd4v/oyez/releases/download/v{version}/oyez.dmg");
        Release { dmg: Some(core::Dmg { url, sha256 }), ..release(version) }
    }

    #[test]
    fn update_goes_through_homebrew_when_it_is_there_and_else_oyez_puts_the_release_in_place() {
        let brew = "/opt/homebrew/bin/brew";
        let upgrade = how(Installed::Homebrew { brew }, &with_dmg("0.4.0"));
        assert_eq!(upgrade, Some(How::Homebrew("/opt/homebrew/bin/brew upgrade --cask oyez".into())));
        let moved = how(Installed::Download { brew: Some(brew) }, &with_dmg("0.4.0"));
        assert!(matches!(moved, Some(How::Homebrew(command)) if command.contains("install --cask --force")));
        let itself = how(Installed::Download { brew: None }, &with_dmg("0.4.0"));
        assert_eq!(itself, Some(How::Itself(with_dmg("0.4.0").dmg.unwrap())));
        assert_eq!(how(Installed::Download { brew: None }, &release("0.4.0")), None, "a feed naming no DMG: its page");
    }

    #[test]
    fn update_before_oyez_knows_how_this_copy_came_opens_the_page() {
        let state = State::default();
        assert_eq!(how_now(&state, &with_dmg("0.4.0")), None, "never itself over a copy Homebrew may keep");
        let known = State { came: Some(Installed::Download { brew: None }), ..State::default() };
        assert!(matches!(how_now(&known, &with_dmg("0.4.0")), Some(How::Itself(_))));
    }

    #[test]
    fn an_update_clicked_twice_runs_once() {
        let mut state = State::default();
        assert!(state.begin_update());
        assert!(!state.begin_update(), "a second click while it runs does nothing");
        state.updating = false;
        assert!(state.begin_update(), "once it ended, again");
    }
}
