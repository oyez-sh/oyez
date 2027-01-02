# What oyez says

Every message a person or an agent can read, in one place, to be judged as a set
(`decisions.md` §16 "Messages"). An error costs trust: oyez says one only when you have something
to do, says what happened in your words, then what to do.

Each message is listed as its code writes it (`{}` and `{name}` are what fills it in), then
where it shows and when, then an example as it reads. Its code writes it with `say!`; a test
(`crates/xtask/tests/messages.rs`) fails when a message is said and not listed here, listed and no
longer said, or holds what no message may (`worktree`, `rev-parse`, "left as it is", "failed to",
"error", "invalid", "unexpected", a home folder written out). `cargo xtask messages` lists what is
missing.

Where a message shows:

- **notice**: what needs you, at the window's bottom right over what is there
  (`oyez-notice`): a coral mark, its words in the text's tone, what you can do in blue
  under them (`Try again`, `Copy output`), `×` to close it. A click on it opens the task it is
  about. It goes once fixed, or closed; closed, it stays closed while it says the same. At most
  three; older ones fold into `2 more`.
- **status bar**: the window's last line, in grey: the agents, what runs, what was just done. One
  line.
- **sheet**: the footer of a sheet or a dialog (new task, add vault, first run, Settings).
- **pane**: a pane's header or its body (a diff, a file).
- **`oyez`**: the command line, on stderr; the sentence, then what a tool printed.
- **agent**: an MCP tool's answer or a refused request, read by an agent and often relayed to you.

## Notices

- `{more} more`
  above the notices, in blue, when more than three need you: a click shows them all.
  > 2 more

## Task folders and copies

A task's folder holds a copy of each repo it names, on its branch. What oyez fixes by itself says
nothing: a copy put on another branch (yours or your agent's choice), an empty folder where a copy
goes (it becomes the copy), a copy whose clone moved (git is told where it went), a clone this Mac
knew and lost (it is a repo to link again), a clone already where a clone would go (it is linked),
this Mac's list of clones unreadable (those in your home are found again), a done task's copy that
would not go (tried again the next day).

- `The {name} folder in this task is not a copy of {repo}, so oyez left it alone. Move it away, then try again.`
  notice, in the task's space, with `try again`; the folder ⌘-click away. Something
  other than a copy of the repo is where its copy goes.
  > The skills folder in this task is not a copy of acme/skills, so oyez left it alone. Move it away, then try again.
- `This task has no copy of {repo}: its branch, {branch}, is checked out in the {name} folder. Switch that folder to another branch, then try again.`
  notice, in the task's space, with `try again`; the folder ⌘-click away. Git takes a
  branch in one place only, and the task's is checked out in your clone or another copy.
  > This task has no copy of acme/api: its branch, task/fix-auth, is checked out in the api folder. Switch that folder to another branch, then try again.
- `This task's copy of {repo} could not be made.`
  notice, in the task's space, with `try again` and `copy output` (what git printed).
  Git would not make the copy, for a reason oyez does not know.
  > This task's copy of acme/api could not be made.
- `This task's folder could not be made: {}.`
  notice, in the task's space, with `try again`. The disk refused it.
  > This task's folder could not be made: the disk is full.
- `` `{repo}` in this task's repos is not a repo's address: write it like github.com/acme/api. ``
  notice, in the task's space, with `try again`. The task file's `repos:` holds
  something that names no repo.
  > `api` in this task's repos is not a repo's address: write it like github.com/acme/api.
- `Task folders would go inside the {} repository, where its git would see them. Set OYEZ_WORK to a folder outside it, then open oyez again.`
  notice, in a task's space; the repository ⌘-click away. `OYEZ_WORK` (or the vault)
  sits inside a code repository.
  > Task folders would go inside the oyez repository, where its git would see them. Set OYEZ_WORK to a folder outside it, then open oyez again.
- `{} is not on this Mac`
  notice, in the task's space, with `Link a folder` and `Clone`. A repo the task names has no
  clone here, and none was found in your home.
  > acme/api is not on this Mac
- `{} could not be cloned.`
  notice, in the task's space, with `copy output` (what git printed); `clone` stays
  beside the repo to try again. The clone you asked for did not finish.
  > acme/api could not be cloned.
- `` `{repo}` is not a repo's address, so there is nothing to clone. ``
  notice, in the task's space. Only from a hand-written `repos:` that slipped through.
  > `api` is not a repo's address, so there is nothing to clone.
- `There is already a folder named {name} there, and it is not this repo. Choose another place.`
  notice, in the task's space, after `clone`. The folder you chose to clone into holds
  one of that name.
  > There is already a folder named api there, and it is not this repo. Choose another place.
- `The {name} folder is a clone of {is}, not {short}. Choose a clone of {short}.`
  notice, in the task's space, after `link a folder`.
  > The api-old folder is a clone of acme/web, not acme/api. Choose a clone of acme/api.
- `The {name} folder is not a clone of {short}. Choose a clone of {short}.`
  notice, in the task's space, after `link a folder`: the folder has no git, or no
  remote.
  > The Downloads folder is not a clone of acme/api. Choose a clone of acme/api.
- `{short} could not be linked: this Mac's list of clones could not be saved.`
  notice, in the task's space, with `copy output`.
  > acme/api could not be linked: this Mac's list of clones could not be saved.
- `The {name} folder has no remote, so it has no address a task can name. Choose a clone of a repo online.`
  sheet (new task), after choosing a folder for its repo.
  > The notes folder has no remote, so it has no address a task can name. Choose a clone of a repo online.
- `The {name} folder's remote is {origin}, which is no address a task can name. Choose a clone of a repo online.`
  sheet (new task), after choosing a folder for its repo.
  > The api folder's remote is /Volumes/backup/api.git, which is no address a task can name. Choose a clone of a repo online.
- `{} is not on this Mac, so it has no copy to set up: link or clone it in the task's space.`
  `oyez setup`, in the task's first pane.
  > acme/api is not on this Mac, so it has no copy to set up: link or clone it in the task's space.

### A task's ports

Every task holds ten ports of its own on this Mac, from `$OYEZ_PORT` (decisions.md §5). Given,
they are kept: something else on one is said, never moved around.

- `{port} is in use by {}, outside this task`
  status bar, grey, once, as you come to a task's space: a program whose folder is not in the
  task's listens on one of its ports (it took it meanwhile); named as the system names it.
  > 41231 is in use by postgres, outside this task
- `{port} is in use by a program outside this task`
  as above, when the system does not say what holds it.
  > 41230 is in use by a program outside this task
- `This task has no ports of its own: all from {FIRST} to {LAST} are other tasks' or in use.`
  notice, in the task's space, with `try again`: every block is held, and its panes have no
  `OYEZ_PORT`. Finished tasks give theirs back each day.
  > This task has no ports of its own: all from 41000 to 48999 are other tasks' or in use.
- `This task has no ports of its own, as oyez's ports.json could not be read: {e}.`
  as above, when this Mac's list of ports cannot be read (a newer oyez wrote it, the disk said
  no); also first, in coral, in `oyez setup`.
  > This task has no ports of its own, as oyez's ports.json could not be read: a newer oyez wrote it: update this one.

### When a task or a board moves

A task's folder follows it to another board, and a board's tasks' folders follow its new name.
A folder of the new board's name already there takes them one by one.

- `This task's folder stayed on {from}: board {to} has a folder of its name already. Move one of them away, then open the task.`
  notice, with what was done first (`fix-auth moved to web`); or in the task's space.
  > This task's folder stayed on core: board web has a folder of its name already. Move one of them away, then open the task.
- `This task's folder could not follow it to {to}: {}.`
  as above. The disk refused the move.
  > This task's folder could not follow it to web: oyez is not allowed to write there.
- `This task's folder moved to {to}, and what runs in it may not find it there: start it again.`
  as above. The way left at the old place could not be made.
  > This task's folder moved to web, and what runs in it may not find it there: start it again.
- `This task's {name} copy moved, and git could not follow it there.`
  as above, with `copy output`. Git did not take the copy's new place.
  > This task's api copy moved, and git could not follow it there.
- `The tasks' folders could not follow board {to}: {}.`
  notice, with what was done first (`board core renamed engine`).
  > The tasks' folders could not follow board engine: the disk is full.
- `The folder of {task} stayed under {from}: board {to} has one of its name already. Move one of them away, then open the task.`
  as above.
  > The folder of fix-auth stayed under core: board engine has one of its name already. Move one of them away, then open the task.

### The disk's reasons

What follows a colon when the disk said no, said plainly; anything else is the system's words.

- `the disk is full`
  after a message's colon.
- `oyez is not allowed to write there`
  after a message's colon.
- `the disk is read-only`
  after a message's colon.
- `no schema version`
  after a message's colon, when one of this Mac's own files (in oyez's folder or `.oyez/`) is
  not one oyez wrote.

## Sync and git

The vault commits what changed and syncs with its remote by itself. What oyez fixes or waits out
says nothing: a remote that moved as the vault pushed (pushed at the next sync), a lock another
git holds (tried again with the next change), a lock a crashed git left more than 10 minutes ago
(taken away, as git says to), a vault made by hand without git (its owner's choice). Offline,
pulled and a clash kept yours are states, in grey (`oyez-sync-states`), not messages.

- `The vault is not synced: its remote did not let this Mac in. Check that git reaches it (git pull in the vault).`
  notice, with `copy output` (what git printed). git's words name a
  refusal: permission denied, authentication failed, a 403.
- `The vault is not synced: its remote is not there. Check its address (git remote -v in the vault).`
  as above. git's words say the repository is not found.
- `The vault is not synced. oyez tries again in a few minutes.`
  as above, for whatever else git said when it fetched or merged.
- `The vault's changes are not pushed: git would not push them. oyez tries again in a few minutes.`
  as above, for a push refused (a hook, a protected branch).
- `The vault is not synced: it is on no branch. Switch it back to its branch, and oyez syncs it.`
  notice. Someone checked out a commit in the vault by hand.
- `{file} changed here and on the remote in a way git cannot merge, so the vault is not synced. Merge it by hand (git pull in the vault).`
  notice. A clash oyez cannot settle by keeping yours (a file git
  cannot merge at all); the vault is left as it was.
  > board.yml changed here and on the remote in a way git cannot merge, so the vault is not synced. Merge it by hand (git pull in the vault).
- `The vault was left in the middle of a merge oyez could not undo. Undo it by hand (git merge --abort, in the vault).`
  notice, with `copy output`.
- `The vault is not synced: its remote has {folder}/ in git, which holds each Mac's own settings, so nothing of it is taken. Remove it there (git rm -rf {folder}, then commit and push).`
  notice. A teammate's push carried oyez's state; pulling it would
  write over the hooks you trusted.
  > The vault is not synced: its remote has .oyez/ in git, which holds each Mac's own settings, so nothing of it is taken. Remove it there (git rm -rf .oyez, then commit and push).
- `The vault is not synced: it has {folder}/ in git, which holds each Mac's own settings. Remove it (git rm -rf {folder}, then commit, in the vault).`
  as above, when the vault's own branch holds it.
  > The vault is not synced: it has .oyez/ in git, which holds each Mac's own settings. Remove it (git rm -rf .oyez, then commit, in the vault).
- `{remote} has {folder}/ in git, which holds each Mac's own settings, so it is not cloned. Remove it there (git rm -rf {folder}, then commit and push).`
  sheet (add vault), after cloning a team's vault.
  > github.com/acme/vault has .oyez/ in git, which holds each Mac's own settings, so it is not cloned. Remove it there (git rm -rf .oyez, then commit and push).
- `The vault's changes are not committed: git does not know your name. Set it (git config --global user.name, then user.email), and oyez commits them.`
  notice, with `copy output`.
- `The vault's changes are not committed. oyez tries again with the next change.`
  notice, with `copy output`: anything else git said (a hook of the vault's, the disk).

### A task's code

What a task's copies changed shows on its card, in its space's status bar and in its diff pane.
Following them, keeping what a task brought and finding what done tasks brought are done again
by oyez (each launch, each read), so a miss says nothing; a file that cannot be read shows as not
shown, and one gone as git listed it is not there.

- `The changes in this task's {copy} copy could not be read.`
  pane (the diff pane), coral, with `copy output`.
  > The changes in this task's api copy could not be read.
- `This task works in no repo, so there is no code to compare.`
  pane (the diff pane), grey: a task of writing or research.
- `Its commits are gone from git: it changed {counts}.`
  pane (the diff pane), grey. A squash merge or a deleted branch let them go; what is left is
  what it was counted.
  > Its commits are gone from git: it changed +184 −22.
- `This file could not be marked as viewed.`
  pane (the diff pane), coral, with `copy output`.
- `No agent works in this space to take it: start one in a pane, then send it again.`
  pane (the diff pane), coral, under a note to an agent (⌘L), kept.
- `Its repo has no default branch to compare with: no origin/HEAD, main or master.`
  behind `copy output`, after the diff pane's `could not be read`.

### What git printed, in oyez's words

What a git oyez ran says when it says nothing itself, or never answers: behind `copy output`.

- `oyez could not run git ({}). Install Apple's command line tools (xcode-select --install), then try again.`
  behind `copy output`, or after a message in `oyez`.
  > oyez could not run git (No such file or directory). Install Apple's command line tools (xcode-select --install), then try again.
- `git {} ended with {exit}, and said nothing.`
  behind `copy output`.
  > git status --porcelain ended with exit 128, and said nothing.
- `git {} took longer than {} s and was stopped.`
  behind `copy output`; a fetch or a push stopped so is offline.
  > git fetch --quiet origin took longer than 30 s and was stopped.
- `git cat-file took longer than {} s and was stopped.`
  behind `copy output`.
- `git cat-file answered short.`
  behind `copy output`.
- `` git counted `{commits}` commits. ``
  behind `copy output`.
- `` git counted `{behind}` commits. ``
  behind `copy output`.

## Hooks and setup

A column's hooks run as a task lands in it; a failure stops the move and says so in a notice, with
`Try again ⌘↵`, `Move anyway` and `Show output` (which brings that tab to the front, focused),
the agents staying in the status bar, its output in a tab beside the agent. A task's copies are set up by `oyez setup` in its first pane. What oyez handles
says nothing: hooks you trusted that cannot be read are nothing trusted (each asked about, and
the next trust starts the list fresh), and what a copy lacks that cannot be listed is none.

- `Not moved to {to}:`
  notice, wherever you are but over the failure's own pane (`oyez-notice`): the move a hook
  stopped, its task taken back; in grey under it the task and what its tool said failed
  (`pane-layout · 1 test failed`), then `Send to {agent} ⇧⌘L` alone while its agent can have it,
  else `Try again ⌘↵` and `Move anyway`. `twice`, `3 times` after it when it failed again.
  > Not moved to done: check failed
- `In {to}:`
  as above, the task left where it went (moved on since, or nowhere to go back to).
  > In done:
- `{title} failed`
  notice, after the heading; also what an agent's next turn hears, and a card's tip
  (under the pointer, selected) after its `hook failed`.
  > cargo test failed
- `{how} in {repo}`
  as above, among several repos.
  > cargo test failed in api
- `in {repo} · {ago}`
  a card's tip, under the pointer or selected, grey after `{title} failed`: where the
  hook failed among several repos, and when it ran (one repo: when only, `4m ago`).
  > in oyez · 4m ago
- `{title} was stopped after {} minutes`
  as above: the hook ran past its time.
  > cargo test was stopped after 10 minutes
- `{title} could not start: {why}`
  as above.
  > cargo test could not start: the api folder it runs in is not there
- `Send to {agent}`
  notice, a failure's one action while its task's agent can have it, by its tab's name, with
  ⇧⌘L: the failure typed into its pane as the failure's pane's `send to {agent} ⌘L` does.
  > Send to pi
- `{agent} is on it`
  notice, the failure's, once sent to its agent, a lime dot its mark; the task and what failed
  in grey under it.
  > pi is on it
- `{agent} moved it to {} again`
  notice, the failure's, while the move its agent made again runs its hooks from the one that
  failed, a violet dot its mark; the task and the hook running in grey under it.
  > pi moved it to done again
- `Moving to {} again`
  as above, moved again by you (Try again, ⌘↵, a drag).
  > Moving to done again
- `{task} in {}{by} · {}`
  notice, the failure's last, in grey: the move landed, every hook passed, for a moment
  (`motion::NOTE_SAID`); ` · fixed by {agent}` when it was sent to one, then how long since it
  first failed.
  > pane-layout in done · fixed by pi · 2m
- `{agent}'s pane is gone`
  pane, the failure's foot, coral, before `send to {agent} ⌘L`: ⌘L found no agent's terminal to
  take its output (its pane closed, its program ended). Sent again once an agent is there.
  > Claude Code's pane is gone
- `the {} folder it runs in is not there`
  after `could not start:`.
  > the api folder it runs in is not there
- `this Mac has no copy of {}`
  after `could not start:`: a hook `in:` a repo the task works in that this Mac has no clone of,
  so it cannot run there, never passing for it.
  > check could not start: this Mac has no copy of github.com/acme/api
- `{} would not start: {}`
  after `could not start:`: the shell hooks run in (`/bin/zsh`) would not start.
  > zsh would not start: oyez is not allowed to write there
- `{named} would not start: {}`
  after `could not start:`, of a hook or a setup command: your login shell, asked its environment
  before it runs, would not start.
  > fish would not start: No such file or directory
- `{named} did not say its environment within {} seconds`
  as above: your login shell took longer than that.
  > fish did not say its environment within 30 seconds
- `{named} did not say its environment`
  as above: it ended without saying it.
  > fish did not say its environment
- `The hooks {name} ran before oyez quit could not be shown again: move it again to run them.`
  notice, at launch: a run of hooks that failed or was cut short as oyez quit comes back in
  its pane, its retry with it; this, when it cannot be read.
  > The hooks fix-auth ran before oyez quit could not be shown again: move it again to run them.
- `it ran nowhere`
  after `could not start:`.
- `its run stopped short: oyez has a bug`
  after `could not start:`: the thread running it ended without a word.
- `Your default hooks did not run: oyez's hooks.yml cannot be read. Fix it, and they run on the next move.`
  notice, with `copy output` (where in the file); `oyez task move`, then where. The
  board's own hooks ran.
- `{} cannot be read: {}`
  behind `copy output`, after the message above.
  > hooks.yml cannot be read: oyez is not allowed to write there
- `{} {e}`
  behind `copy output`, after the message above: where in the file, and what.
  > hooks.yml line 3: `hooks` holds keys like `on_status`
- `This hook is trusted for this move only: it could not be kept ({why}).`
  notice, after you chose to trust a hook.
  > This hook is trusted for this move only: it could not be kept (oyez is not allowed to write there).

### What an agent hears of a move it made

In an MCP tool's answer and `oyez task move`'s output (decisions.md §10).

- `no hooks run for {column}`
  > no hooks run for review
- `{column}'s hooks run now, in order: {all}`
  > review's hooks run now, in order: cargo test, cargo clippy
- `{column}'s hooks run on from {failed}, where they failed: {all}`
  agent, a move to the column a failed move was stopped from, from where it took the task back:
  its retry, on from the hook that failed (its checks say which), as ⌘↵ retries it.
  > done's hooks run on from check, where they failed: check, push
- `{column}'s hooks run once the person confirms them in oyez, in order: {all}`
  > done's hooks run once the person confirms them in oyez, in order: push, open the PR
- `{column}'s hooks run in order: {all}; {one} waits for the person to confirm it in oyez`
  > done's hooks run in order: cargo test, push; push waits for the person to confirm it in oyez
- `{column}'s hooks run in order: {all}; {} and {last} wait for the person to confirm them in oyez`
  > done's hooks run in order: test, push, open the PR; push and open the PR wait for the person to confirm them in oyez
- `{when}; if one fails, the task goes back to {from}. How they end reaches your next turn.`
  > review's hooks run now, in order: cargo test; if one fails, the task goes back to doing. How they end reaches your next turn.
- `{when}. How they end reaches your next turn.`
  > review's hooks run now, in order: cargo test. How they end reaches your next turn.
- `skipped: {}`
  after the hooks that run, those of the column the task skips (`in:`, `tags:`), each with why.
  > done's hooks run now, in order: check, land on main; skipped: publish (not tagged release); if one fails, the task goes back to review. How they end reaches your next turn.
- `no hooks run for {column}; {skipped}`
  every hook of the column skipped.
  > no hooks run for done; skipped: publish (not tagged release)
- `not tagged {}`
  why a hook is skipped, after its name: the task has none of its `tags:`; also in the run's pane
  (`▍ publish · skipped: not tagged release`).
  > not tagged release or beta
- `not in this task's repos`
  as above: the task works in none of its `in:` repos.

### `oyez setup` and `oyez link`

In the task's pane, each line oyez writes after a violet bar (`oyez-setup`).

- `could not start: {why}`
  `oyez setup`, coral, under a command.
  > could not start: zsh would not start: oyez is not allowed to write there
- `zsh would not start: {}`
  after `could not start:`.
  > /bin/zsh would not start: oyez is not allowed to write there
- `not kept as trusted ({e}): it is asked about next time`
  `oyez setup` and `oyez link`, coral, after you answered `a` (always).
  > not kept as trusted (the disk is full): it is asked about next time
- `oyez could not write to this terminal: {}.`
  `oyez`, on stderr: its terminal closed, or a pipe broke.
  > oyez could not write to this terminal: Broken pipe.
- `The folder this terminal is in is gone: cd into the copy again, then run it there.`
  `oyez link`, on stderr.
- `This task has no copy of a repo, so there is nothing to link into.`
  `oyez link`, on stderr.
- `This task has several copies: run it in the one it is for ({}).`
  `oyez link`, on stderr, outside the copies.
  > This task has several copies: run it in the one it is for (api, web).
- `{file} is not inside the repo: name a file in it, like .env or config/keys.json.`
  `oyez link`, on stderr.
  > ../secrets.env is not inside the repo: name a file in it, like .env or config/keys.json.
- `Your checkout has no {file} ({}): name a file that is there.`
  `oyez link`, on stderr.
  > Your checkout has no .env (~/code/api): name a file that is there.
- `{file} line {line}: {why}`
  `oyez setup`, after its commands: what of `repos.yml` it could not use, as `oyez check` says it.
  > repos.yml line 3: a key that names no repo
- `{reference}: {e}`
  `oyez setup`, on stderr: the task it was named cannot be found.
  > fix-auth: no task has this id
- `The vault could not be read: {e}.`
  `oyez setup`, on stderr.
  > The vault could not be read: oyez is not allowed to write there.

### Reasons, after a colon

- `it is garbled ({e})`
  after a message's colon, when one of oyez's own files is not JSON.
  > it is garbled (offset 2: expected a key)
- `a newer oyez wrote it: update this one`
  after a message's colon, when one of oyez's own files was written by a newer oyez.
- `the vault has {folder}/ in git, which holds each Mac's own settings, so none of it is used: remove it with git rm -rf {folder}, then commit, in the vault`
  after a message's colon, when the vault's git holds oyez's state (cloned by hand with it): the
  hooks trusted and the layouts saved there were chosen by whoever committed them, so they are neither
  read nor written. `-f`: a file oyez changed there since would stop `-r`.
  > the vault has .oyez/ in git, which holds each Mac's own settings, so none of it is used: remove it with git rm -rf .oyez, then commit, in the vault
- `git could not say whether the vault has {STATE_DIR}/ in it ({why})`
  as above, when git cannot read the vault's last commit: nothing of it is used either.

## Agents and connect

Connecting an agent adds oyez's hooks and tools to its own config, backed up and undone exactly
(Settings › Agents). What oyez handles says nothing: a backup of its own that is garbled is
none (a disconnect then takes out only what is oyez's), and agents connected to an oyez that
moved are brought up to date at launch.

### Settings › Agents, and at launch

- `Your agents may not report to oyez: they could not be brought up to date.`
  notice, with `open Settings` and `copy output`, at launch: oyez moved, and the
  agents' hooks still name the old one.
- `This oyez has no command line beside it ({oyez}), so connected agents would report to nothing. Install oyez again, then connect.`
  Settings › Agents, coral, above the agents.
  > This oyez has no command line beside it (/Applications/oyez.app/Contents/MacOS/oyez), so connected agents would report to nothing. Install oyez again, then connect.
- `Codex asks once to trust these hooks, the next time it starts.`
  Settings › Agents, grey, under Codex's details.
- `oyez could not read {}: {why}. Fix that, then connect again.`
  Settings › Agents, coral, under the profile; `oyez welcome`, after `×`.
  > oyez could not read ~/.claude/settings.json: it is not JSON (offset 812: expected a value). Fix that, then connect again.
- `oyez could not add itself to {}: {why}. Fix that, then connect again.`
  as above.
  > oyez could not add itself to ~/.claude/settings.json: its `hooks` is not a JSON object. Fix that, then connect again.
- `oyez could not take itself out of {}: {why}. Fix that, then disconnect again.`
  as above, on disconnect.
  > oyez could not take itself out of ~/.pi/agent/mcp.json: its `mcpServers` is not a JSON object. Fix that, then disconnect again.
- `{} kept changing as oyez wrote to it, so oyez did not change it. Try again.`
  as above: the agent rewrote its config each time oyez read it.
  > ~/.claude/settings.json kept changing as oyez wrote to it, so oyez did not change it. Try again.
- `` Claude Code did not take oyez's tools: `{said}` said no. Try again. ``
  as above, with `copy output` (what `claude` printed).
  > Claude Code did not take oyez's tools: `claude mcp` said no. Try again.
- `` Claude Code did not answer `{said}` within {} s. Try again. ``
  > Claude Code did not answer `claude mcp` within 30 s. Try again.
- `Claude Code would not start ({}). Try again.`
  > Claude Code would not start (oyez is not allowed to write there). Try again.
- `Claude Code was not found where your shell looks, so it cannot be given oyez's tools. Connect again once it is.`
  as above, on connect.
- `` Claude Code was not found where your shell looks, so its `{}` server stays in {}. Disconnect again once it is. ``
  as above, on disconnect.
  > Claude Code was not found where your shell looks, so its `oyez` server stays in ~/.claude.json. Disconnect again once it is.
- `{failed} And oyez's backup of it, {}, could not be put back: {e}.`
  as above, after the sentence it follows.
- `{} could not be read: {}.`
  as above, and after a message's colon.
  > ~/.codex/config.toml could not be read: oyez is not allowed to write there.
- `{} could not be made: {}.`
  > ~/.pi/agent/extensions could not be made: the disk is full.
- `{} could not be written: {}.`
  > ~/.claude/settings.json could not be written: oyez is not allowed to write there.
- `{} could not be removed: {}.`
  > ~/.pi/agent/extensions/oyez.ts could not be removed: oyez is not allowed to write there.
- `oyez's backup {} could not be read: {}.`
  > oyez's backup ~/Library/Application Support/oyez/backups/claude.json could not be read: oyez is not allowed to write there.

What follows `could not read` or `could not add itself to`:

- `it is not JSON ({e})`
- `it is not a JSON object`
- `` its `permissions` is not a JSON object ``
- `` its `permissions.allow` is not a JSON list ``
- `` its `hooks` is not a JSON object ``
- `` its `hooks.{event}` is not a JSON list ``
  > its `hooks.Stop` is not a JSON list
- `` its `mcpServers` is not a JSON object ``
- `` it holds another server named `oyez`, which oyez never changes ``

### What an agent hears when it is refused

An MCP tool's answer, or `oyez` in a pane, read by the agent and often relayed to you. Each says
what to do, often which tool to call.

- `refused: not from one of oyez's panes or hooks, so nothing was run or typed`
- `refused: oyez cannot tell this agent is in one of its panes. If it is, reconnect it in Settings › Agents, then start it again`
- `the live tools work from an oyez pane: run the agent in a task's pane`
- `oyez is not running, and this tool needs it open: open oyez, then call it again`
- `oyez did not answer in time: try again`
- `oyez answered in a way this oyez does not know: update oyez`
- `oyez is busy with other requests: try again in a moment`
- `oyez did not answer in time: its window is busy. Try again in a moment.`
- `oyez has no vault open`
- `oyez shows no window on that vault: show it in oyez, then ask again`
- `the vault at {} is not open in this oyez`
  > the vault at ~/team-vault is not open in this oyez
- `this oyez names no vault, and several are open: update oyez`
- `` there is no task `{task}` in this vault ``
  > there is no task `fix-auth` in this vault
- `` the space of `{task}` is not open in oyez: call open_space first ``
  > the space of `fix-auth` is not open in oyez: call open_space first
- `` the space of `{task}` is not open in oyez, so no agent is there: open it with ⌘P (or open_space), start an agent in it, then send it again ``
- `` the space of `{task}` is open already: start its agent there ``
- `{task} has no shell pane to start {agent} in`
  > fix-auth has no shell pane to start Claude Code in
- `task {task} was deleted`
- `there is no pane {} in this space`
  > there is no pane 4 in this space
- `no pane {} of {task} is open in this oyez`
  > no pane 2 of fix-auth is open in this oyez
- `no agent works in the space{task}: start one in a pane, then ask again`
  > no agent works in the space of `fix-auth`: start one in a pane, then ask again
- `there is no pane {name} here`
  > there is no pane fabu here
- `{named} is a pane of task {other}: an agent reaches only its own task's panes`
  > core/fix-auth/fabu is a pane of task core/fix-auth: an agent reaches only its own task's panes
- `no pane {handle} in {task}: its panes are {}`
  > no pane fabu in fix-auth: its panes are dore, mivo
- `there is no file at {}`
  > there is no file at docs/plan.md
- `cleared the checks of {task}, as they ran when the task landed in {column} {ago}: {lines}`
  agent, `clear_checks`: how the run it cleared went, for it to tell you.
  > cleared the checks of yaml-colours, as they ran when the task landed in done 2w ago: × check · 3 failed, land on main · not run
- `cleared the checks of {task} until oyez quits: their file could not be deleted ({why}), so they come back when this vault opens again`
  > cleared the checks of fix-auth until oyez quits: their file could not be deleted (oyez is not allowed to write there), so they come back when this vault opens again
- `{task} has no checks: nothing to clear`
  > fix-auth has no checks: nothing to clear
- `the hooks of {task} are running: clear its checks once they end`
  > the hooks of fix-auth are running: clear its checks once they end
- `{} is running something: wait for it, or run in a new pane`
  > mivo is running something: wait for it, or run in a new pane
- `{} runs are going in this space: wait for one to end, or close one`
  > 4 runs are going in this space: wait for one to end, or close one
- `nothing was run in {} with run`
- `there is no other terminal in this space: open_pane opens one, run runs a command in it`
- `no place for a pane beside {}`
- `{} is your own: an agent never closes its own pane`
- `{} is the last in its space: it stays`
- `{} has changes the person has not saved: it stays`
  > a pane by its handle (`mivo`), or `pane 3` when it has none
- `only an agent in a pane of {task} writes as one`
- `the command is empty`
- `a run is one line: join commands with && or ;`
- `a run is typed as is: no control characters (U+{:04X})`
  > a run is typed as is: no control characters (U+001B)
- `` `{name}` is off: {} ``
  > `open_pane` is off: the person turned panes off for agents in Settings › Agents
- `` no tool `{name}` ``
- `` oyez does not do `{other}` ``
- `not JSON: {e}`
- `created, and not started: oyez could not read the new task's id`
- `created, and not started: {why}`
- `arguments are an object`
- `` `{key}`: {} takes nothing ``
- `` `{key}` is not something {} takes: {} ``
  > `colour` is not something create_task takes: board, title, spec, status, repos
- `` `{key}` is a string ``
- `` `{key}` is required ``
- `` `command` is required ``
- `` `path` is required ``
- `` `key` is required ``
- `` `value` is required ``
- `` `pane` is required ``
- `` `{key}` is true or false ``
- `` `{key}` is a whole number ``
- `` `{key}` is a string or a list of strings ``
- `` `columns` is a list of strings ``
- `` `repos` is a list of strings ``
- `` `tags` is a list of strings ``
- `` `fields` is an object of fields to set ``
- `` name the `task`: outside an oyez pane there is none of its own ``
- `nothing to update: give a status, title, tags, fields or board`
- `wait {most} seconds at most, then call wait_for_exit again: your turn comes back to you meanwhile`
- `read {MAX_READ_LINES} lines at most at once`
- `` `direction` is right or down, not `{other}` ``
- `` `{task}`: {e} ``
  > `fix auth!`: a task id is letters, digits and - _
- `` `{new}`: {e} ``
- `` `{here}`: {e} ``

What the app says when a request is not one it reads (an `oyez` of another version, a tool not
oyez's):

- `not a request oyez understands: {e}`
- `not a request oyez understands: {why}`
- `this oyez speaks version {VERSION} of its protocol, not {version}: update oyez`
- `` this oyez does not know `{kind}`: update oyez ``
- `` `{word}` is not a state: working, waiting or done ``
- `nothing was asked`
- `a request is at most {} KiB`
- `the request could not be read: {e}`
- `not a request of agents' states`
- `not a request of a task's space`
- `oyez's answer could not be read ({why}): update this oyez, or the app`
- `oyez could not be reached ({e}).`
- `oyez hung up without answering: try again.`
- `oyez's answer was too long to read.`

What follows a colon there:

- `no version`
- `no {key}`
- `no kind`
- `no seconds`
- `no lines`
- `no pane`
- `no pid`
- `no text`
- `its code`
- `no answer in it`
- `an answer of a kind it does not know`
- `not UTF-8`

## The command line

`oyez` on stderr, after `oyez:` (or `oyez status:`, `oyez mcp:`); its usage errors after them
say `(see oyez help)`.

- `` `{flag}` needs a value ``
- `` `--starting` is claude, pi or codex, not `{name}` ``
- `` `link` needs a file from your checkout, like `oyez link .env` ``
- `` `open` needs a file, like `oyez open docs/plan.md` ``
- `` --line is a line number, not `{value}` ``
- `` `send` needs what to send, like `oyez send /quality-check` ``
- `` `settings get` needs a setting, like boards.fold_tests ``
- `` `settings set` needs a setting and a value, like boards.fold_tests off ``
- `` `settings` is list, get or set ``
- `` `board` needs a subcommand: board list, board new <name> ``
- `` `board new` needs a name ``
- `` `task` needs a subcommand: list, new, show, path, section, move, edit ``
- `` `task new` needs a title ``
- `` `task new` needs --board <board> ``
- `` `task section` needs a name: task section Implementation ``
- `` `task move` takes one status ``
- `` `task move` needs a status, a board or both: task move <task> <status> [--board <b>] ``
- `` `--set` takes key=value ``
- `nothing to edit: use --title or --set key=value`
- `` unknown command `{} {sub}` ``
  > unknown command `task delete`
- `` unknown command `{word}` ``
- `` `{}` is not something this command takes ``
  > `--force` is not something this command takes
- `` `{flag}` is not an option of `{command}` ``
- `Run it in a task's pane, or in a copy on its branch (task/<id>).`
  `oyez setup` and `oyez link`, outside a task.
- `Run it in a task's pane: its agent is started on its task.`
  `oyez welcome`, outside a task.
- `oyez open shows a file in a task's space: run it in a task's pane in oyez.`
- `oyez send types into a task's agent: run it in a task's pane or hook in oyez, or name the task, TASK_ID=<id> oyez send ...`
- `oyez is not running: open it, then run this again.`
  `oyez open` and `oyez send`.
- `There is no file at {}.`
  `oyez open`.
  > There is no file at docs/plan.md.
- `The folder this terminal is in is gone: cd into a folder that is there, then run it again.`
  `oyez open`.
- `This Mac gives no home folder: connect your agent in Settings › Agents.`
  `oyez welcome`.
- `oyez could not tell where it is ({e}): connect your agent in Settings › Agents.`
  `oyez welcome`.
- `welcome asks in a terminal: run it in one, or connect your agent in Settings › Agents.`
  `oyez welcome`, run where nothing can answer it.
- `your username could not be kept: {e}`
  `oyez welcome`, coral, after `×`.
  > your username could not be kept: the disk is full
- `the brief is not shown beside: {why}`
  `oyez welcome`, grey, as its agent starts.
- `Its program is not where it was found: look for agents again in Settings › Agents.`
  `oyez welcome`.
- `{} would not start: {}.`
  `oyez welcome`: the agent chosen.
  > /opt/homebrew/bin/claude would not start: oyez is not allowed to write there.
- `oyez could not update: {why}`
  `oyez install-release`, on stderr: a release's review only.
- `say working, waiting or done`
  `oyez status`, on stderr; an agent's hook, which never fails.
- `` say working, waiting or done, not `{word}` ``
- `{flag} takes a number, not {value}`
  > --exit takes a number, not nothing
- `` `{other}` is not one of --harness, --session, --resume, --message, --command, --cwd, --ended, --exit, --duration-ms, --turn ``
- `` TASK_ID `{task}` and OYEZ_PANE `{pane}` do not name a pane ``

## Settings

This Mac's settings, read and changed from outside Settings: by `oyez settings`, or an agent's
`get_settings` and `update_settings`, through the running app. What limits agents stays yours.

- `turned {} {}`
  agent, `oyez`: a switch changed; status bar, in grey after the agent's name, with undo.
  > Claude Code turned off Fold tests
- `set {} to {}`
  the same, of a shortcut.
  > Claude Code set Clear the pane to ⌘K
- `{key} not set back`
  status bar, a notice: undo, when the value it had can no longer be (its keys another's since),
  then why.
  > keys.ClearPane not set back: ⌘K is Split right’s already.
- `{key} is {now} already: nothing changed`
  agent, `oyez`: a setting set to what it is, said nowhere else.
  > boards.fold_tests is off already: nothing changed
- `{title} is yours to change, in Settings › {page}: {why}`
  agent, `oyez`: a setting that limits agents, or the update check, refused; listed beside it too.
  > Agents open panes is yours to change, in Settings › Agents: an agent never lifts its own limits
- `` `{value}` is not something {key} takes: {ON_OFF} ``
  > `maybe` is not something boards.show_ids takes: on or off
- `` `{value}` is not keys oyez reads: {} ``
  > `cmd-` is not keys oyez reads: keys holding cmd, ctrl or alt, as cmd-shift-k; or default (⌘K)
- `keys holding cmd, ctrl or alt, as cmd-shift-k; or default ({})`
  agent, `oyez`: what a shortcut takes, in its listing and after a refusal.
  > keys holding cmd, ctrl or alt, as cmd-shift-k; or default (⌘D)
- `` oyez has no setting `{key}`: its settings are general.*, agents.*, boards.* and keys.* (a shortcut, by its command), each listed with what it takes ``
  > oyez has no setting `sound`: its settings are general.*, agents.*, boards.* and keys.* (a shortcut, by its command), each listed with what it takes
- `oyez answered what this oyez cannot read ({e}): update oyez`
  agent, `oyez`: the app's list of settings unreadable, from an app of another version.

## Vaults

- `The {} folder holds other files, and a vault needs a folder of its own: choose an empty one.`
  sheet (first run, add vault), or a notice, after Open folder.
  > The Documents folder holds other files, and a vault needs a folder of its own: choose an empty one.
- `The vault is made, but git could not start its history.`
  sheet (first run, add vault), coral, with what git printed.
- `The vault is there, but oyez's settings could not be saved ({e}): add it again at the next launch.`
  notice, after Open folder.
- `The {name} vault could not be read: {}. It shows nothing until it can be.`
  notice, at launch.
  > The work vault could not be read: oyez is not allowed to write there. It shows nothing until it can be.
- `This vault comes back at the next launch: oyez's settings could not be saved ({e}).`
  notice, after Remove from oyez.
- `The vault's new name is not kept for the next launch: oyez's settings could not be saved ({e}).`
  notice, after a rename in the switcher.
- `The vaults are back in their order: oyez's settings could not be saved ({e}).`
  notice, after a vault was dragged in the switcher.
- `Finder could not show the {name} folder: it is not where it was.`
  notice, after Show in Finder.
  > Finder could not show the team-vault folder: it is not where it was.
- `Finder could not show the {name} folder ({e}).`

## Files and the vault

The vault's files are yours: what oyez cannot use as written is said with the file, and `open`
goes where it is fixed. oyez's own files (in `.oyez/` and oyez's folder) are its to look after:
one garbled is started fresh (settings set aside beside it first), and what is only a convenience
(where the window was, recent tasks, files viewed, a task's checks and kept diff, a draft layout
for a column) is kept quietly or not at all.

### Cards about the vault's files

- `{}: {}`
  notice, with `open`: the first of the vault's files oyez cannot use as written.
  > boards/core/board.yml: line 3: `hooks` holds keys like `on_status`; the board uses the default columns
- `{note} · {}`
  as above, with how many more.
  > boards/core/board.yml: line 3: `hooks` holds keys like `on_status` · 2 more files
- `its folder could not be read ({why}): its tasks are as last read`
  after a board's folder, above.
  > boards/core: its folder could not be read (Too many open files): its tasks are as last read
- `it could not be read ({why}): its card is as last read`
  after a task's file, above.
- `it could not be read ({why}): the boards are as last read`
  after `boards`, above.
- `line {line}: {why}`
  after `board.yml` or `repos.yml`, above, and in `oyez check`.
- `` a layout for `{column}` is never used: `{column}` is not a column of this board ``
- `` a state for `{column}` is never used: `{column}` is not a column of this board ``
- `` hooks for `{status}` never run: `{status}` is not a column of this board ``
- `` line {line}: `{key}` is not a hook oyez runs (it knows `on_status`) ``
- `` line {line}: `in` names {repo}, which repos.yml does not list: no task here works in it ``
  in `oyez check` only, knowing the vault's `repos.yml`: a hook's `in:` names a repo no task of
  the vault is in (mistyped, or copied from elsewhere), so it never runs.
  > boards/core/board.yml: line 6: `in` names github.com/acme/ap, which repos.yml does not list: no task here works in it
- `{e}; the board uses the default columns`
  > line 2: `columns` is a list, like `[todo, done]`; the board uses the default columns
- `` a task's file name is its id: lowercase letters, digits and single hyphens, like `fix-auth.md` ``
- `{id} was not moved: {why}.`
  notice: a move written back to the task's file, refused; the card goes back.
  > fix-auth was not moved: oyez is not allowed to write there.
- `{id} was not renamed: {why}.`
  as above, for a title typed in the title bar.
- `{id}'s tags were not changed: {why}.`
  as above, for tags set from the task menu's Tags….
- `The boards are back in their order: it could not be saved ({e}).`
  notice, after a board was dragged in the sidebar; the rows go back.
  > The boards are back in their order: it could not be saved (oyez is not allowed to write there).
- `The vault could not be read again ({why}): its boards are as last read.`
  notice.
- `Changes made to this vault outside oyez show only once oyez opens again: it could not follow them ({e}).`
  notice: macOS would not follow the vault's folder.
- `The {name} vault could not be read: {}. It shows nothing until it can be.`
  notice, at launch.
- `oyez's settings could not be read, so they are back to their defaults: the old ones are kept beside them, in {}.`
  notice, at launch.
  > oyez's settings could not be read, so they are back to their defaults: the old ones are kept beside them, in settings.unreadable.json.
- `oyez's settings could not be read ({e}), so it runs on its defaults.`
  as above, for settings a newer oyez wrote: never written over.
- `Settings could not be saved: {why}.`
  Settings, coral.
- `Panes start without oyez's shell integration: USER, HOME or SHELL is not set.`
  notice, at launch.
- `Panes start without oyez's shell integration: its scripts could not be written ({why}).`
  notice, at launch.
- `Agents cannot report to oyez this time ({e}): quit oyez and open it again.`
  notice, at launch.

### Notes after something you did

At the status bar's right, in grey, a fact, gone after 5 s. One with why it did not all happen is
a notice, the fact then why (`board core not renamed: board web already exists`), until you go
elsewhere.

- `{task} moved to {to}`
- `{task} not moved`
- `{task} moved to {} anyway`
- `{task} · {}'s hooks ran`
- `{agent} started {task}`
- `board {from} not renamed`
- `{from} kept its name`
- `{name} stays`
- `{column}'s layout kept`
- `tasks landing in {column}: {words}`
- `{column} is {words} now`
  > parked is canceled now
- `{column}'s state kept`
- `board.yml not opened`
- `repos.yml not opened`
- `views.yml not opened`
- `view {} not saved`
  a notice, why after it: a filter saved as a view (`save as view…`) that `views.yml` would not
  take; the filter stays on the board, as it was.
  > view my web not saved: views.yml could not be written: the disk is full.
- `its views name it as it was: {why}`
  after `board core renamed app`: `views.yml` could not follow the rename, so its views of the
  board show nowhere until it is edited.
- `image not pasted`
- `it could not be saved ({}).`
  after `image not pasted`.
- `not opened`
- `{task} is gone`
- `couldn’t move {file} to the Trash · `
  a notice, the reason after it, with `Try again`.
- `permission denied`
- `its path is not UTF-8`
- `there is no Trash here`
- `its folder stayed at {}: {why}`
  after `drag-cards deleted`.
  > its folder stayed at ~/oyez/work/core/drag-cards: permission denied
- `{name} stayed in .oyez: {why}`
- `its branch stayed: {why}`
- `git would not delete it in the {name} clone`

What a board's edit refused says after it:

- `a column's name is one line, not empty`
- `` this board already has a column `{to}` ``
- `` the {what} of `{from}` is written in a way oyez does not edit ``
- `` `{name}` is where a task is done: it stays ``
- `board.yml cannot be read: {e}`
- `` this board has no column `{column}` ``
- `board.yml would not read back as the edit says`
- `board.yml would not read back: {e}`
- `oyez would have changed more of the file than it meant to, so it changed nothing ({why})`
- `` `{id}` could not be renamed with its column, nothing was: {e} ``
- `` `{name}` has {tasks}: move them first ``
  > `review` has 3 tasks: move them first

### A task's file and other files

- `This task is gone from the vault.`
  notice, in a task's space.
- `{} could not be read ({why}): it shows as last read.`
  notice, in a task's space.
  > fix-auth.md could not be read (oyez is not allowed to read it): it shows as last read.
- `{} was not saved: {why}. Your text stays here: save again once that is fixed.`
  notice, in a task's space.
  > fix-auth.md was not saved: the disk is full. Your text stays here: save again once that is fixed.
- `Your side of {} could not be kept aside ({why}): copy it out before you go on.`
  notice, as the file changed elsewhere while you edited it.
- `This space opens fresh: its saved layout could not be read ({e}).`
  notice, in a task's space: a layout a newer oyez saved, or one the vault's git holds,
  never written over.
  > This space opens fresh: its saved layout could not be read (a newer oyez wrote it: update this one).
- `This space's layout is not kept for next time: {e}.`
  notice, in a task's space.
- `macOS did not show its file picker ({e}).`
  notice, after ⌘O.
- `Your shell would not start in this pane ({why}). Close it and open another.`
  pane, coral.
- `{name} could not be read: {why}.`
  pane (a file's tab), coral, with Show in Finder.
  > notes.md could not be read: oyez is not allowed to read it.
- `it is a folder`
- `it is not a file`
- `Not saved: {}.`
  pane (a file's tab), coral.
- `Changes made to this file elsewhere do not show here: {why}.`
  pane (a file's tab), grey.
- `its folder is not there`
  after the line above.
- `{name} is not a folder`
- `macOS would not follow changes in {name}`

### Sheets

- `a task needs a title`
  sheet (new task).
- `` `{typed}` is not a repo's address: write it like github.com/acme/api. ``
  sheet (new task).
- `{file} could not be read ({why}), so this task starts from the default.`
  sheet (new task), about `template.md`.
- `paste the team vault's git remote`
  sheet (add vault).
- `name the vault: its name in the switcher`
- `choose the vault's folder`
- `{} is in oyez already: it is in the switcher.`
  > team-vault is in oyez already: it is in the switcher.
- `paste the git remote of your team's vault`
  first run.
- `say where the vault goes, like ~/oyez`
- `this Mac gives no home folder for ~: write the full path`
- `{text} is not a full path: write it like ~/oyez`
- `{remote} could not be cloned: it did not let this Mac in. Check that git reaches it (git clone in a terminal).`
  sheet (first run, add vault), with `copy output`.
  > github.com/acme/vault could not be cloned: it did not let this Mac in. Check that git reaches it (git clone in a terminal).
- `{remote} could not be cloned: there is no repository there. Check its address.`
- `{remote} could not be cloned: it is out of reach. Check this Mac is online, then try again.`
- `{remote} could not be cloned.`
- `{remote} is not a vault: it has no boards folder. Check its address.`
- `{remote}'s clone could not be read.`
- `{why} Its clone at {at} could not be removed: {}.`
- `A shortcut needs ⌘, ⌃ or ⌥: that key would be typed.`
  Settings › Shortcuts.
- `{shown} is {name}’s already.`
  > ⌘K is Clear pane’s already.

### `oyez`'s answers

On stderr, after `oyez:`; an MCP tool says the same.

- `` no vault at {}: create a board with `oyez board new <name>`, or set OYEZ_VAULT ``
- `The vault at {} could not be read: {e}.`
- `This Mac gives no home folder: name the vault, --vault <path>.`
- `` no board `{}` in this vault ``
- `no task matches {}`
  `oyez task list <query>` and `list_tasks`, when the query finds none (on stdout: an answer, not a failure).
  > no task matches #web pricing
- `` no board `{from}` in this vault ``
- `` no board `{board}` in this vault ``
- `` board `{name}` already exists ``
- `` board `{}` already exists ``
- `` `{name}` is not a valid board name: use lowercase letters, digits and single hyphens ``
- `` `{id}` is already a task in {} ``
- `` a file `{}.md` is already in {} ``
- `` `{}` is on board `{board}` already ``
- `` board `{to}` already has a task `{}`: nothing moved ``
- `` `{reference}`: {e} ``
  > `fix`: this id is in several boards (core, web): use board/id
- `` `{status}` is not a column of board `{}`: {} ``
  > `doing` is not a column of board `core`: todo, review, done
- `a status is one column name, not a list`
- `name the column to move it to`
- `--set {key}: {}`
- `{} could not be read: {e}`
- `{}: {e}`
- `` no `## {}` in {} ``
  > no `## Implementation` in boards/core/fix-auth.md
- `` `{task}` could not be read: {e} ``
- `` `{task}` was opened before, and only a task just created starts its agent this way: open it with ⌘P and start one there ``
- `` `{created}` is not a date: use YYYY-MM-DD ``
- `` `{key}` is not a valid key: use letters, digits, `_` and `-` ``
- `{what} is one non-empty line`
- `{what} cannot be empty`
- `` `{name}` is not a username: letters, digits, - _ and ., like xd4v ``

### What is wrong with a `board.yml`, `repos.yml` or a task's front matter

After `line N:` in a notice and `oyez check`.

- `a board needs at least one column`
- `a column name is one non-empty line`
- `` column `{column}` appears twice ``
- `` `columns` is a list, like `[todo, done]` ``
- `a status's hooks are a list of commands`
- `` `on_status` maps a status to its commands ``
- `` `hooks` holds keys like `on_status` ``
- `` a column's layout is one name, like `review` ``
- `` `layouts` maps a column to its layout ``
- `` `{name}` is no layout: review, agent-task or none ``
- `` a column's state is one word, like `done` ``
- `` `states` maps a column to its state ``
- `` `{name}` is no state: not-started, started, done or canceled ``
- `` `{}` is not part of a hook (it has {has}) ``
  a board's hook has `name`, `cmd`, `in`, `once` and `tags`; a repo's setup command, `name` and
  `cmd`.
  > line 6: `once` is not part of a hook (it has `name` and `cmd`)
- `` `in` is a repo, or a list of them ``
- `` `in` names no repo: write it like github.com/acme/api ``
- `` `once` is true or false ``
- `` `{title}` says both `in` and `once`: one or the other ``
  > line 8: `tell my phone` says both `in` and `once`: one or the other
- `` `tags` is a list of words, like `[release]` ``
- `` `tags` names no tag: write them without `#`, like `tags: [release]` (a `#` starts a comment) ``
  `tags: #release` is YAML's comment: read, it would run the hook for every task.
- `a hook`
- `` a hook named `{name}` ``
- `` {said} has no `cmd` to run ``
- `a repo's setup is a list of commands`
- `` `{}` is not a repo's address: write it like github.com/acme/api ``
- `` `{}`: its commands go under `setup:`, one per line ``
- `` `{repo}` is not a repo ``
- `` `{}` is not read: views go under `views:` ``
- `` a view is keys: its `name`, and `show:` ``
- `` `views:` is a list of views, one `- name:` each ``
- `` the view `{name}` names `{board}`, which is not a board here ``
  in `views.yml`: a board renamed by hand, or deleted; the view shows nowhere.
  > views.yml: line 4: the view `web` names `site`, which is not a board here
- `` `{}` is not part of a view (it has `name`, `show` and `boards`) ``
- `` a view with no `name` is left out ``
- `a view has a name`
  a view saved with no name (never from the app, whose empty name saves nothing).
- `{FILE} cannot be read: {e}`
- `{FILE} could not be read: {}.`
- `{FILE} could not be written: {}.`
- `{FILE} could not be made: {}.`
- `{FILE} would not read back as the edit says`
- `{FILE} would not read back: {e}`
- `an indent where nothing nests: nested keys line up under their parent`
- `indent with spaces, not tabs`
- `` a `- item` line must follow a `key:` line ``
- `` expected `key: value` ``
- `` a key is letters, digits and `_-./:@~+`, with no spaces ``
- `` `{key}` appears twice ``
- `` `{}` appears twice ``
- `list items line up under each other`
- `` `>` is not supported: write `|`, which keeps each line as written ``
- `` a `|` (or `|-`, `|+`) ends its line; its text is the lines under it ``
- `more text after a quoted value`
- `a quoted value is never closed; values stay on one line`
- `not supported in a task file: keep values to plain text, quotes and lists`
- `` a value with `: ` needs quotes ``
- `unknown escape in a quoted value`
- `` a `[` list is never closed; lists stay on one line ``
- `a list item is plain text or quoted`
- `more text after a list`

### What is wrong with one of oyez's own files

After `it is garbled (...)`, rarely seen: a file of oyez's own garbled is started fresh.

- `more text after the value`
- `expected {what}`
- `nested too deeply`
- `expected a value`
- `` expected `,` or `]` ``
- `expected a key`
- `` expected `,` or `}}` ``
- `a number does not start with 0`
- `expected digits`
- `` expected digits after `.` ``
- `expected digits in the exponent`
- `a number`
- `a string is never closed`
- `a control character inside a string`
- `an unknown escape`
- `` `\u` takes four hex digits ``
- `a lone surrogate`
- `not a task's checks: {why}`
- `not a task's marks: no schema version`
- `not this Mac's ports: no schema version`
- `not a list of windows: no schema version`
- `not an order of boards: no schema version`
- `not the boards' views: no schema version`
- `not a saved space: {why}`
- `no column`
- `no time`
- `no panes`
- `no focus`
- `a pane without an id`
- `a pane that shows none of its tabs`
- `a tab that is not an id`
- `a pane that shows a tab it does not hold`
- `a node that is neither a pane nor a split`
- `a split without an axis`
- `a split without a ratio`
- `a split without its first side`
- `a split without its second side`
- `a tab or a split appears twice`
- `no file name to write`
- `oyez is not allowed to read it`
- `it is not there`
- `macOS did not say who you are, so there is no shell to start`
- `no program to follow`

## About

About and its licences open from the oyez menu. Run outside its app (`cargo run`), oyez has no
licences to show: only a developer sees that.

- `About could not open. Try again from the oyez menu.`
  notice, with `copy output` (what macOS said).
- `The licences could not open. Try again from About.`
  as above, from About's `licences`.
- `This oyez runs outside its app, which holds the licences. Run cargo xtask bundle, then open the app.`
  notice, from About's `licences`, run outside a bundle.
- `oyez hit a bug last time.`
  notice, once after a panic, with `Show report` (the report in Finder) and `Report it` (a new
  issue on GitHub); either, or `×`, and it is not said again.

## Updates

oyez looks for its next release in the background and updates itself, as Homebrew or the app.

- `cannot run curl: {e}`
  behind `copy output`, as an update is looked for.
- `oyez is up to date`
  status bar, grey, after Check for updates; it fades.
- `oyez could not look for updates: this Mac seems offline.`
  as above. A check of its own says nothing: it tries again later.
- `oyez could not look for updates: try again later.`
  as above.
- `oyez’s update feed did not verify, so oyez ignored it: try again later.`
  as above. A check of its own says nothing of a feed it ignores: nothing is yours to do.
- `oyez’s update feed could not be read, so oyez ignored it: try again later.`
- `oyez’s update feed links away from oyez.sh, so oyez ignored it.`
- `the feed is not text`
  behind the above, never shown.
- `Homebrew could not update oyez: {why}.`
  notice, with `download` and `copy output` (what Homebrew printed), only when oyez is still
  the old version on disk: `why` is Homebrew's first `Error:` line, in its words. When the new
  version is there, Homebrew's other trouble is not said: `oyez 0.5 installed · restart`.
  > Homebrew could not update oyez: your Command Line Tools are below the minimum supported version.
- `Homebrew could not update oyez.`
  as above, when Homebrew printed no `Error:` line (or one too long for a notice).
- `oyez could not update itself: Homebrew took more than 10 minutes.`
  as above.
- `oyez could not update itself: this Mac has no shell to run Homebrew in.`
- `oyez could not update itself: {name} would not start ({}).`
  > oyez could not update itself: zsh would not start (oyez is not allowed to write there).
- `oyez updates itself only from Applications: move it there, or download the update by hand.`
  notice, with `download`: run from Downloads or its DMG.
- `oyez could not update itself: macOS does not let you change the {name} folder. Download the update by hand.`
  > oyez could not update itself: macOS does not let you change the Applications folder. Download the update by hand.
- `oyez could not update itself: it does not run from an app. Download the update by hand.`
- `oyez could not update itself: it could not tell where it is ({e}).`
- `oyez could not update itself: this Mac gives no home folder to download it to.`
- `oyez could not update itself: {}.`
  notice, with `download`, and `copy output` when a tool printed anything: oyez put
  the release in place itself, and one step refused.
  > oyez could not update itself: the new oyez is not signed by its developer.

What follows `could not update itself:` there:

- `it could not be downloaded: this Mac seems offline`
- `it could not be downloaded`
- `the download could not be read ({})`
- `the download is not the release the feed names`
- `the release could not be opened`
- `the release holds no {APP}`
  > the release holds no oyez.app
- `the release holds oyez {}, not {}`
  > the release holds oyez 0.3, not 0.4
- `the release holds no version oyez can read`
- `the new oyez could not be copied out of the download`
- `the new oyez is not signed by its developer`
- `Gatekeeper refused the new oyez`
- `the new oyez could not be put in place ({})`
- `what an earlier update left could not be cleared ({})`
- `its folder could not be made ({})`
- `{} is in no folder`
- `{program} said no, and nothing more`
  > /usr/bin/hdiutil said no, and nothing more
- `{program} took more than 5 minutes`
- `{program} would not start ({})`

After an update:

- `oyez could not open again ({why}): quit it, then open it yourself.`
  notice, after *restart*.
- `it does not run from an app`
  after the line above.
