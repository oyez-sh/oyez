# Column states: not started to canceled

Status: the states are built (core, releases, the timeline, the quiet columns, light folders,
starting assigns, `list_boards`); the pie in the column header, a card's dot following its
column, and **State ▸** in the column menu wait on `card-redesign`, which reworks the card and
the header they are drawn in (David, 1 January 2027).

The task is `column-states` on the `oyez` board; its spec is the long form of this page. The
drawings are kept by David (1 January 2027): `mockups/oyez-board.html` (the board, the steps, the
sizes, canceled's marks, a card's dot) and `mockups/oyez-board-column-menu.html` (State ▸).

## The rule

Each column is not started, started, done or canceled; done and canceled are both finished, and
only done counts as shipped. Until now a board's last column was where a task was done, so a
`canceled` column could not sit after `done` without a release listing the canceled tasks and none
of the done ones.

## What decides a column's state (`BoardConfig::states`, pure)

1. `board.yml`'s `states:`, a map from a column to its state, read kindly (any case, a space or
   `_` for the `-`, `cancelled`); one that is none of the four reads as if not written, and
   `oyez check` says why with its line.
2. A column named `canceled` or `cancelled` is canceled.
3. The last column not canceled is done, unless `states:` says what it is (as before: the last
   column was done).
4. By name: `done` is done; `ongoing`, `in-progress`, `doing` are started, even first (this vault's
   `releases` board starts with `ongoing`, and starting a task there assigned it by that name);
   `backlog`, `todo`, `triage` are not started.
5. The first column is not started; any other is started.

A board with no `states:` line works as before, but for one thing said in the spec: starting a
task now assigns it in any started column (`review` included), from a column that is not started.

## What moved from "the last column" to the state

| where | was | now |
| ----- | --- | --- |
| a release (`xtask/src/next.rs`) | the last column | the done columns, never canceled |
| the done timeline (`core::timeline`, `app/src/timeline.rs`) | the last column | the done columns, the breadcrumb naming them |
| what a task brought (`vaults::done_tasks`) | the last column | the done columns |
| the quiet column (`board_view`, `app/src/board.rs`) | the last column | every finished column, each with its own `27 more` |
| light task folders (`core::lighten`) | the last column | every finished column |
| go to and search (`core::goto`, `core::search`) | the last column ranked lower | every finished column |
| deleting a column (`board::delete_column`, the column menu) | never the last | never the board's only done column, nor its only column |
| starting assigns (`core::you`) | by name, `ongoing` or `in-progress` | any started column, from one that is not |
| `list_boards`, `oyez board list --json` | the columns and their counts | each column's state too |

The last column's hooks were never special: every column's hooks run once per repo (§9); only the
words in decisions.md said "the last column's".

## The file

`states:` is written as `layouts:` is: one line per column, surgically (`board::set_state`,
`ops::set_state`), kept on a rename, gone on a delete, the block gone with its last line. A state
a column's name and place already give it is never written: choosing it takes its line out, so a
board's file says only what it must.

## Still to build (after `card-redesign`)

- **The pie** before each column's name, 7 px, centred on the name's x-height, in the header's
  grey: an empty ring (not started), a started column's share `k / (n + 1)` among the board's
  started columns only, full (done), a ring struck through corner to corner (canceled). The ring
  and the disc are a round div, bordered or filled; the wedge and the stroke are a path painted in
  a canvas (`gpui::PathBuilder`, `arc_to`), so any step is one path. Its share is pure
  (`core`), tested for 1, 2 and 4 started columns.
- **A card with no agent live takes its column's pie as its dot,** at the dot's 6 px: a card's dot
  is its agents' while one is live, violet or coral while its hooks run or failed, else its
  column's state. The idle ring's grey while the column is not finished, the quiet grey once it is.
- **State ▸** in the column menu, after Layout for tasks here, its four beside it, the column's own
  grey and `current`; a choice is `ops::set_state`, off the UI thread.
- `wikilinks`'s status circle is the same pie, drawn by the same code.
