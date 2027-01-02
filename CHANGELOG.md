# Changelog

Each version's entry opens with its headline, what a user would feel, at most 140 characters:
the what's-new banner and the update card say it, and the release's notes start with it. `cargo xtask release` refuses a
version whose entry is missing or has none.

## 0.8.0 · 2027-01-02
Ask your agent to change a setting, every task gets its own ports, and a hook says where it runs and for which tasks.

- Ask your agent to turn a setting on or off, or to change a shortcut, and it does, as Settings would: the status bar says it once, `Claude Code turned off Fold tests · undo`. What limits agents stays yours (Agents open panes, Bring agents back at launch, Confirm before hooks run, Check for updates automatically): an agent asking is told where you change it. In a shell, `oyez settings` lists them, `get` and `set` them.
- Every task gets its own ports: `$OYEZ_PORT` and the nine after it, free on this Mac and the same each time you open the task, in every pane, hook and `repos.yml` setup command. Five copies of one web app run five dev servers at once. Setup says the task's ports, and when a program outside the task takes one, the status bar says which.
- A hook in `board.yml` says where it runs and for which tasks: `in: github.com/acme/api` only in that repo's copy, `once: true` one time for the whole task, not once per repo, `tags: [release]` only for tasks tagged so. A hook a task skips says so in its place in the run's pane, and is never a failure. Changing one of these asks you to trust the hook again. An oyez before 0.8 leaves such a hook out, so add them to a shared board once everyone has updated.
- A click on a notice opens the task it is about: a move a hook stopped lands on its run's pane, a delete that failed on its task. Its buttons and × do only what they say.
- A card's tip shows when the pointer rests on it, never because the card is selected.
- A shortcut set back to its default in Settings › Shortcuts no longer takes the key from a command that holds it since: it is refused, as any key already taken is.

## 0.7.0 · 2027-01-01
Cards say what matters first and never cut a word, a board keeps views by #tag and @person, and a column's pie says its state.

- A card's title is whole, wrapped at its words, bright while something is on it and grey at rest. Nothing on a card is cut with `…`: a part with no room goes whole, into its tip.
- A card's id has a line of its own under its title, a long one broken after a hyphen. Settings › Boards › Show task ids on cards turns them off.
- A card says what is happening only when something is: `hook failed`, what its agents need from you, in blue (`needs permission 3m`, `needs you`, `finished`), a hook or a command running. A click on what they need opens the pane that waits. With nothing happening, a task with work shows its code and checks.
- Every tag on a card shows whole: no more `+2`.
- Rest the pointer on a card for a second, or select it, and its tip says what the card leaves out: which hook failed and when, how many agents, how long one has thought, its age.
- Save views of a board: Filter ▸, in a card's menu or on a right-click of the board, picks an assignee and tags, and `save as view…` names it. Views live in `views.yml` at the vault's root, the same for everyone who opens it, for one board or every board. `@me` is whoever is looking.
- The board's title says its view, `oyez / mine ▾  7 of 23 tasks`, and its `▾` lists the others: ⌃1 to ⌃9 switch, ⌃0 shows all tasks. A board opens in the view you left it in, and the status bar still counts every agent, in the view or not.
- `oyez task list '@me'` lists your tasks, and agents list tasks by assignee too: `@name`, `@me`, `@none`.
- Each column is not started, started, done or canceled, and a small grey pie before its name says which. A card with no agent at work takes its column's pie as its dot.
- A `canceled` column can go after `done`: both are finished and quiet, and only done counts as shipped, in the done timeline too. Set a column's state from its menu, State ▸; a board that never says one reads as before.
- Starting a task assigns it to you in any started column, whatever its name.

## 0.6.0 · 2027-01-01
Tag your tasks and find them by #tag, an update stays said until you take it, and after one the status bar says what's new.

- Give a task tags, `web`, `auth`: they end its card's line, and a click on one shows only its tasks, the columns in place, until `clear` or Escape. Set them in the new task sheet, the vault's tags offered as you type, the most used first, or from a card's menu, `Tags…`.
- `#web` in go to (⌘P) and search (⇧⌘F) finds the tasks tagged so, and `#web drag` narrows them. Agents set tags as they create or change a task, reusing the vault's, and list tasks by them: `oyez task list '#web pricing'`.
- After an update, the status bar says `new in 0.6 ↗`: a click opens the release's notes, the pointer on it lists each release since the one you ran. × lets it go.
- A new version is said 5 seconds after launch, not a minute, and `oyez 0.7 is out · update` stays until you update: no later check, restart or answer takes it away, and it shows offline too. An update that fails is a notice beside it, so `update` is still there to try again.
- An update Homebrew refuses says why, in Homebrew's words: `Homebrew could not update oyez: your Command Line Tools are below the minimum supported version.` One that put the new version in place is `installed · restart`, whatever Homebrew said after.
- Homebrew 7 upgrades oyez again: the cask no longer asks for a macOS version, which Homebrew 7 refuses.
- Settings › General says what checking for updates sends, and, turned off, what it costs.
- A stopped move's notice has *Show output*: the run's pane in its task's space, in front, focused and at its last line, so `retry ⌘↵` and sending it to your agent work at once. Another vault's notice opens there too.
- ⌘L sends a failed hook's output to your agent once. When the agent's pane has closed, the pane says whose, `Claude Code's pane is gone`, and the next agent you start can get it.
- A card moved on, back and on again while its hooks still run now runs its hooks again, and its agent is told where it ended.
- A link on a coloured prompt segment keeps the prompt's colours instead of turning an unreadable blue; ⌘ still underlines it.
- The settings button at the sidebar's foot opens Settings.
- ⌘W closes the done timeline and takes you back where you were; ⌘[ and ⌘] skip it after.

## 0.5.0 · 2026-12-31
What needs you comes up as a notice in the window's corner, a card shows a dot per agent, and oyez has a new icon: a flag.

- What needs you is a notice at the window's bottom right, not a coral line of the status bar: what happened, why, and what you can do, `Try again ⌘↵`, `Copy output`, `Move anyway`. × closes it; three show at most, the rest fold into `2 more`. The status bar keeps the agents and what runs.
- Grey notes in the status bar (`copied`, a pull, an update's answer) go after 5 seconds.
- A card with several agents shows a dot for each, waiting on you first, up to three, the lime ones breathing together.
- A card's line says only what its dot can't: one agent at work shows how long, `release-notes · 3m`, not `thinking`. A failed hook reads `hook failed` in coral, whole even in the narrowest column; hover it for which hook, where and when.
- A space's title bar says its task's column, `oyez / Fix auth · review`, and follows every move.
- Links in a pane are blue before you hold ⌘: URLs and your tasks (`board/id`, `task/<id>`, an id like `fix-auth`). ⌘-click opens them, as before.
- Drop files from Finder on a pane and their paths are typed at its prompt, quoted as ⌘V types them, so a screenshot dropped on an agent's pane gives it the path. The pane under the pointer takes them, and the keyboard.
- Send feedback from the ? beside settings, ⇧⌘P or the new Help menu: it opens a GitHub issue with your oyez, macOS and Mac filled in, sent only when you submit it there. The ? also opens the docs.
- After a crash, *Report it* opens an issue with the report in it, your home folder written `~`.
- A new icon: a flag that says OYEZ. In the Dock it follows your Mac's appearance, light or dark.
- When a program in a pane asks macOS for your Desktop, Documents or Downloads, the prompt now says why: `A program in an oyez pane wants to read your Desktop.`

## 0.4.0 · 2026-12-29
oyez is open source, under MIT. A hook stops at the line that failed and says which, and a wide board scrolls sideways.

- oyez is open source, under MIT: the code is yours to read, fork and change. It lives at `github.com/oyez-sh/oyez` now, and updates come from there.
- A hook stops at its first failed line, one line or a block, and says which: `push failed at line 2: git push`. A hook that used to go on past a failure now fails.
- Hooks and `repos.yml`'s setup commands run in zsh, with your login shell's `PATH`, whatever your shell, so a board means the same on every Mac. One that needs another shell says so: `bash -c '…'`. What your login shell prints as it starts shows in the hook's pane.
- A board wider than its window scrolls sideways: swipe with two fingers, ⇧ and the wheel with a mouse, ← and → into a column out of view, or hold a card at the board's edge.
- An image in a pane (pi's screenshots) keeps its proportions as it scrolls out, cut at the pane's edge instead of squashed.
- Ask your agent to clear a task's old failed checks, and the coral goes from its card. It asks you first.
- A vault whose remote cannot be reached says offline again, not a failed sync, with newer versions of git.
- oyez already checks for updates once a day. The check now also sends the version you run, so we know when we can stop supporting an old one. Nothing else is passed or stored: no ID or anything that would help us identify a user and match two checks. To send nothing, turn off Settings › General › Check for updates automatically.

## 0.3.0 · 2026-12-16
Every pane has a name you can say, search finds what agents drew over, and your board's hooks run where you can watch.

- Every terminal has a handle, four made-up letters beside what runs in it: `tamo claude`, `rizu nodemon`. Say it to your agent and it reads that pane by it.
- ⌘L copies the focused pane's address (`fix-auth/tamo`), or a file's path. ⌘-click a handle in a terminal to go to its pane.
- ⇧⌘F finds what a terminal showed earlier, even lines an agent has since drawn over, and says when (`2h ago`). They are kept across quitting, on this Mac only. ⌘K forgets them.
- When a task lands in a column with hooks, they run in a pane of its task: each step, its output as it comes, its time. One that fails turns the pane coral, with `send to claude ⌘L`, `copy` and `retry ⌘↵`.
- A run of hooks that failed, or that quitting cut short, comes back with oyez, ready to retry from where it stopped.
- Messages say what happened, then what to do, with `try again`, `open` or `copy output` where they help.
- What oyez can fix, it fixes and says nothing: an empty folder where a task's copy goes, a copy whose clone moved, a stale git lock.
- About oyez, in the app menu and ⇧⌘P.
- oyez no longer reads trusted hooks or a saved layout from a `.oyez/` your vault's git holds, where a pull could change them, and says how to take it out.

## 0.2.0 · 2026-12-14
Update oyez in one click, nothing to download or drag. And ask an agent to start a task.

- Clicking *update* updates oyez, never a browser, never a DMG to drag. With Homebrew on your Mac it goes through Homebrew; a copy you downloaded moves to Homebrew the first time.
- Without Homebrew, oyez updates itself: it downloads the release, checks its checksum, Apple's signature and Gatekeeper, then puts it in place. If anything is off, nothing changes and the status bar says why, with *download*.
- Then `oyez 0.3 installed · restart` opens the new version in one click. With agents working, it asks first.
- Settings › General says how your copy updates.
- Ask an agent to create a task and start it: its space opens behind the window, its copies are set up, then the same agent, in the same profile, starts there and reads its task. Your agent asks you before each one; Settings › Agents › Agents open panes turns it off.
- From 0.1.x, this update still opens GitHub once: it is the last DMG you drag.

## 0.1.1 · 2026-12-14
Close the window and your agents keep working. oyez stays in the menu bar, and says which one waits on you.

- Quitting while an agent works asks first and names what it would stop: Stop agents and quit, or Keep them working.
- Keep them working closes the window and takes oyez out of the Dock. The menu bar keeps the line, `2 agents working · 1 waiting on you`, and a click opens any agent's pane.
- Settings › Agents › Bring agents back at launch (off unless you turn it on): each space that had an agent opens behind the window, its agent resumed and waiting on you.
- Hold ⌘ over a link and the status bar says where a click goes, before you click. An `http` link to another machine shows an open lock.
- Settings › Agents reads like the welcome: each agent once, a switch for each profile, what connecting does said once.
- oyez keeps your agents' connections up to date at launch, backed up as before. Nothing to reconnect by hand.
- When a newer oyez is out, hovering its line in the status bar shows what each release since yours brings.

## 0.1.0 · 2026-12-13
Never leave an agent waiting.

oyez is a native Mac workspace for running coding agents in parallel. Every task gets its own
terminals, branch and markdown file.
