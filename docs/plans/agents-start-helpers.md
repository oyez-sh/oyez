# Agents start helpers and wait on them: plan

- **Status:** proposed, for David to judge (2 January 2027). No code until the calls below are
  made. Task: `oyez-app/agents-start-helpers-and-wait`.
- **Drawn:** `mockups/oyez-space-helper.html` (a space with a helper pane, its tab through its
  life, what the agent that started it hears, the card, the status bar), every new element a
  draft.
- **Changes, once called:** decisions.md §3 (a third exception), §7 (a helper's turn over),
  §10 (three tools, `oyez send`'s "no MCP tool"), §20 (the mockup's row); positioning.md §1, §5
  and §11 Retired, in the commits that build it.

## In one sentence

**An agent you ask can start another agent beside it, hand it work and wait for its turn to end,
in a pane of the same task you can see.** That agent is a *helper*; the one that started it, its
*caller*. Everything else below is a consequence or a limit.

## Why it earns its place

The loop is "an agent works visibly in a task's pane, its dot tells you whether it works or
waits on you, and you decide". Today the back and forth between two agents ("have Codex review
this", "now fix what it found") is yours: you copy a diff into one pane, its answer into the
other, and watch both. With helpers you ask once; the agents carry the words; each works in a
pane of its own, with its own dot, and what needs you (a permission, a question) still comes to
you, blue, as from any agent. More work happens where you can see it, and nothing new asks for
your eye.

What it is not: a way for oyez to start agents (the agent you asked does, through a tool you
approve each time), a tree of agents (a helper starts none), or work out of sight (no helper
without a pane, no helper of an agent oyez cannot hear).

An agent can almost do this today: `run` can type `codex '...'` into a pane. But `run` waits for
a command to exit, not for an agent's turn to end, folds its pane when the caller's turn ends,
and runs whatever the agent writes. The three tools below wait on the agent's own state, as its
hooks report it, and start only an agent you connected.

## The tools

Three MCP tools, live ones (they need the app), acting only in the caller's own space, as `run`
and `open_pane` do. **An agent reaches only the helpers it started**; `read_pane` still reads
any pane of its space, as today.

| Tool | Takes | Does | Asks you |
|---|---|---|---|
| `start_agent` | `prompt`, `agent`?, `name`? | starts a connected agent in a new pane beside the caller's, told `prompt` | each time |
| `send_to_agent` | `pane`, `text` | types `text` into a helper whose turn is over and sends it | no (proposed) |
| `wait_for_agent` | `pane`, `seconds`? (at most 60) | waits for a helper's turn to end, or for it to wait on you | no |

### `start_agent`

- **Which agent:** `agent` names one connected in Settings › Agents, as `oyez-start` proposes to
  name them: `codex`, `claude`, `pi`, a profile after a colon (`claude:personal`, the profile's
  label). Omitted, the caller's own harness in the caller's own profiles, as
  `create_and_start_task` picks (`agents::starting`). Only a connected agent, because only one
  whose hooks report to oyez has a dot and can be waited on: a helper oyez cannot hear would
  work unseen, and its wait would never end.
- **What runs:** its program, in the profile's variable, the prompt its one argument, quoted as a
  shell word (`CODEX_HOME=~/.codex-work codex 'Review the diff of ...'`), typed into a new shell
  pane in the caller's folder and run, so the prompt shows in the pane as typed. A prompt is its
  starting one, never a send after launch (a harness just launched is not ready: the race
  `create_and_start_task` already avoids). Never a flag or a command the agent writes.
- **Where:** as every agent's new pane goes (§6 Space, `place_for_agent`): beside the caller's when
  it is the only pane, else a tab of the pane next to it, shown unless you type in it, the
  keyboard left where it is. Its tab reads as any pane's: its handle, then in grey its `name`
  (`reviewer`, as ⌘R sets one), else what runs (`codex`).
- **Said:** the answer, `started Codex in rizu, beside you: wait_for_agent rizu waits for its
  turn to end`; the status bar, for 5 s, `Claude Code started Codex in rizu` (the note
  `create_and_start_task` says, `{agent} started {task}`, naming a pane instead of a task).
- **In the same copy:** a helper works in the caller's folder, on the same copy of the code. Two
  agents editing the same files at once trip over each other, as they would in one folder by
  hand; the tool's description says so, and that separate work is a task of its own
  (`create_and_start_task`, its own copy).

### `send_to_agent`

- Types `text` into the helper's pane and sends it, as `oyez send` and ⌘L do (one bracketed
  paste, then Return), only when its turn is over: while it works the wait would read a turn
  that is not the one asked for, and while it waits on you the question is yours.
- Answer: `sent to rizu: wait_for_agent rizu waits for its answer`.
- Not asked each time (proposed): it reaches only an agent you approved starting, and that agent
  asks its own permission for what it runs. Asked each time, every round of a review would stop on
  you, which is the juggling this removes. **David's call.**

### `wait_for_agent`

- Waits on the helper's **next settled state after the last thing it was told** (its prompt, or
  the last send): its turn over (`oyez status done`) or waiting on you (`waiting`). A state from
  before the send does not count; one reached since, answered at once.
- **Never polled:** the connection is held as `wait_for_exit`'s is, and answered from the UI when
  the helper's hook report arrives (the same report that lights its dot), or at its deadline.
- **60 seconds at most**, then the caller gets its turn back (§10: no tool call waits longer) and
  gets on with its own work, asking again later. The answers:

| The helper | The caller hears |
|---|---|
| turn over | `rizu's turn is over · 3m 12s`, then its last message (below) |
| waits on you | `rizu waits on the person: needs permission (Allow cargo test auth::?). Tell them; it goes on once they answer, then wait again.` |
| working | `rizu still working · 1m 00s · running cargo test auth::` (its running command, as its header says), else `· thinking` |
| not heard from yet | `rizu still starting · 40s: it may be asking the person something on screen; read_pane rizu shows it` (a trust dialog before its first hook) |
| its program ended | `rizu has ended: its agent exited, the pane is a shell` |
| closed | `rizu is closed` |

- **Its last message, when its harness says it.** A turn's end report carries the agent's last
  message where its hook has it (Claude Code's `Stop` payload, Codex's, pi's `agent_end`: to be
  checked on each before building), and the answer hands it back whole, at most 16 KB, the rest
  cut with where to read it. Kept in memory for that one helper until the wait takes it, never on
  disk (a message, not a command's output: §8 stays true). A harness that does not say it gets
  `read_pane rizu reads its answer`. This is the exact answer, where Herdr reads the screen.

## A helper is an agent like any other

- **Its dot** is on its tab, on the card (stacked, §7: waiting on you first, 3 at most, the count
  in the tip), in the sidebar, in the status bar's count, ⇧⌘U, banners, the quit sheet. Nothing
  about it is drawn new; the mockup shows it only to be sure.
- **You can type into it**, stop it, close it; it is your pane as much as the caller's.
- **A question or a permission is yours**, always: blue at once, a banner, and the caller is told
  it waits on you. The caller never answers for you (`send_to_agent` is refused then).
- **Its turn over is its caller's to read** (the one new rule, §7): it stays quiet (the hollow
  ring, `done` in its tab) while the agent that started it works, and once the wait has handed
  it back it is read, as if you had seen it. If the caller stops without reading it, it waits on
  you like any agent's turn over: blue, counted, a banner. So a review handed back in seconds
  never posts `Codex finished` to you, and one nobody read never goes unseen. A caller that works
  on for long holds it quiet that long: the caller's own turn ending is what lights it, the one
  moment its answer is yours to look at.
- **It lives until it is closed**, as any agent lives as long as its command (§7). The caller may
  close it with `close_pane` once nothing more is needed (the description says so); ⇧⌘T brings
  it back, its session resumed. A caller that ends leaves its helpers as plain agents of the task.
- **The link is kept with the space** (`helper_of` on its pane in the space file), so after a
  relaunch, both resumed, the caller still reaches it.

## The limits

Each is one refusal, in words the agent can act on.

- **A helper starts no helpers:** `rizu was started by another agent, so it starts none of its
  own`. One level, so a mistake never grows into a tree.
- **Three helpers a task at once:** `fix-auth has 3 helpers already (rizu, doka, fabu): close one
  with close_pane first`. Each is a process and a bill; a loop that starts them is bounded.
- **Not connected:** `gemini is not connected in oyez; these are: claude, claude:personal, codex`.
- **Not from an agent's pane** (a shell, a hook): `start_agent starts an agent beside yours; call
  it from an agent's pane`. A hook starting an agent is `oyez-start`.
- **Not its helper:** `tamo is not a helper of yours: you talk only to the agents you started`.
- **Busy:** `rizu is working: wait_for_agent rizu, then send`; `rizu waits on the person (needs
  permission): it is theirs to answer`.
- **Too long:** a prompt or a send over 8,000 characters: `a prompt of 12,400 characters is over
  the 8,000 start_agent takes: write it to a file in the task's folder and point rizu at it`.
- **Agents open panes off:** the three tools are not offered and are refused, as `run` is.
- **Another task:** out of scope. It is `create_and_start_task` and `oyez send`; reading across
  spaces is `cross-space-panes`.

## Decisions it changes (David's call)

1. **§3, a third exception** to "oyez never starts an agent nor types anything into it of its
   own accord": an agent you ask starts a helper beside it, through a tool you approve each time,
   `start_agent` (§10). The first two (the welcome, `create_and_start_task`) stand.
2. **`start-task-same-harness`'s "never starts, types into or runs anything in a task that
   exists"** was the narrowness of `create_and_start_task`, which reaches another task. This acts
   only in the caller's own space, beside itself, where `run` already types and runs; its own
   narrowness is a connected agent, your approval each time, one level, three at most.
3. **§10, `oyez send`'s "No MCP tool: an agent talking to itself has no use for it":** an agent
   talking to its helper does; `send_to_agent` is that tool, reaching only its helpers.
4. **§7, a helper's turn over is its caller's to read** (above).
5. **Positioning:**
   - §5, "It doesn't start or prompt your agents. You do." becomes "oyez doesn't start or prompt
     your agents. You do, or an agent you ask, in a pane you can see." The old line goes to §11
     Retired.
   - §1, "it does not pick, start, prompt or dispatch them (§3), so it is never orchestration"
     stays true of oyez, and says why: "an agent you ask may start a helper; oyez only carries it
     out, where you can see it".
   - §2's "Not for: anyone who wants oyez to pick, start or prompt their agents for them" stays.
   - The site gets a task on `landing-page` once it is built.

## Open questions, with a recommendation each

1. **Any connected agent, or only the caller's harness?** Any connected one (Claude Code asking
   Codex for a review is the case), the caller's own by default.
2. **How many, and what the card shows past three?** Three helpers a task; the card already
   stacks three dots and its tip counts the rest (`4 agents, 1 needs permission`), so nothing new.
3. **Does a helper end once its answer is read?** No: it stays until closed, so you can read it,
   type into it, and the caller can ask it again. The caller closes it when done.
4. **`send_to_agent` asked each time?** No (above); David's call.
5. **Helpers of helpers?** No, one level (above).

## Building it, once called

Test first, as always; pure in core, thin in the app.

- **core:** the agent named (`codex`, `claude:personal`) read against the connected profiles,
  with the refusal naming them; the start line from a profile and a prompt, quoted
  (`agents::start_line` grown a prompt); the wait's answer from a helper's state, the time it was
  last told something and now, each row of the table above; the read rule (a helper's turn over
  quiet while its caller works, read once waited on, blue once its caller stops) as a flag on
  the helper's `Agent` (its turn held for its caller) that `Agent::lit` reads, set and cleared
  by `Agents`, which alone sees both panes: so every surface (card, sidebar, count, ⇧⌘U,
  banners, the Dock) still reads one function; the limits, each with its words (`say!`,
  `docs/messages.md`).
- **protocol:** `StartAgent`, `SendToAgent`, `WaitForAgent`, **all three needing the pane's
  secret**, the wait too: it acts only on the caller's own helpers, and its answer marks a turn
  read, so a forged wait could put out a blue dot you should see (§10 "A pane proves it is
  one"); `helper_of` in the space file.
- **app:** the start reuses `create_and_start_task`'s start and `run`'s placement; the wait holds
  its connection as `wait_for_exit` does and is answered from `agents_model`'s report; the send
  is `oyez send`'s typing, aimed at a pane.
- **mcp:** the three tools, `start_agent` in `ASKS`, the other two in `TRUSTED`; adding tools
  makes Codex tables out of date, reconnected at launch (`samples::expected_from`), as for
  `create_and_start_task`.
- **Checked by hand:** Claude Code starting Codex for a review and reading its answer; a
  helper's permission prompt reaching you blue while the caller hears it; the last message in
  each harness's turn-end payload.
