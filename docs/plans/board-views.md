# A board's saved views: plan

- **Status:** agreed and drawn (David, 1 January 2027: "we're good to go"), being built.
- **Spec:** the task `oyez/saved-board-views`; `mockups/oyez-board-view`, `oyez-board-views-menu`,
  `oyez-board-filter-menu`, `oyez-new-view`, `oyez-board-tag`; decisions.md §6 Board (it reverses
  "Views: removed before they were built", revamp item 11). Builds on `task-tags`
  (`board_view::tagged`, `tags::Listing`).

## The rules, each in a sentence

1. **A view is a name and what it shows**: `#tags` and `@people`, the language `oyez task list`
   and `list_tasks` read. `@me` is whoever looks, `@none` no one, `@marie` Marie.
2. **A view shows the tasks that have every tag it names and are assigned to any person it
   names.** Tags are matched whole, in any case (as a click on a tag filters); a word that is
   neither is left out, so a view that reads nothing shows every task.
3. **The vault's views are in `views.yml`, at its root, the same for everyone**; a view shows on
   the boards its `boards:` names, or on every board without one.
4. **Filter ▸, in any right-click on the board and in the title's `▾`, ticks people and tags;**
   each tick filters at once and the menu stays open for the next.
5. **A filter gets `save as view…`**: a name field in its place, `every board` beside it (off:
   this board only); ↵ or a click away saves, Escape leaves.
6. **The title says where you are**: `oyez / mine ▾  7 of 23 tasks`; a filter not saved,
   `oyez / #web @me ▾  3 of 23 tasks  save as view…  clear`. A board with no view and no filter
   reads as today, `oyez  23 tasks`.
7. **The `▾` opens the views menu on a click or the pointer resting on it**, as the `+` menu
   does: the board's views with their query and ⌃1 to ⌃9, `all tasks` ⌃0, Filter ▸, Edit
   views.yml….
8. **A board opens in the view it was last in, per window**; a filter not saved goes when another
   board is shown, as the tag filter does. Kept in `.oyez/windows.json`, never the vault.
9. **The counts are the view's, the status bar the vault's.** No hint of what waits outside a view
   (David: it competed with the status bar); the status bar and the sidebar's dots say it.
10. **Cards leave unsaid what the view says of all of them**: its tags, and the assignee when it
    names one person.

## Calls made while drawing (David, 1 January 2027)

- No typed filter field (⌘F stays unbound on a board): Filter ▸ is the one way to filter, and
  typed queries stay where they are (`views.yml`, `oyez task list`, `list_tasks`).
- No views in go to (⌘P): it was getting crowded.
- No avatar click to filter: a click on an avatar reads as changing the assignee.
- No key for the `▾` menu: its items have theirs.
- ⌘[ goes back through places, not views: a view is how a board is shown, not a place. This keeps
  `history::History` as it is; ⌃0 and the menu go back to all tasks.

## `views.yml`

```yaml
views:
  - name: mine
    show: "@me"
  - name: phase 5
    show: "#phase-5"
    boards: [oyez]
```

- Read forgivingly (`core::views_file`): no file, no views; a view with no name is left out and
  said; one with no `show:` shows every task; a `boards:` naming no board shows nowhere. What is
  left out is said by `oyez check` with its line, as `repos.yml`'s is.
- Written surgically: a view saved is one `- name:` item appended under `views:` (the key made
  when the file has none), the rest of the file byte for byte, and read back before it is written.
- A board renamed rewrites its name in each `boards:`. A board deleted leaves its views, shown
  nowhere, until `views.yml` is edited.
- `@me` is you as the vault knows you (`you::Finder::in_dir` at its root: your username in
  Settings, else git's and ssh's), found once off the UI thread.

## Where it is built

- **core (pure, tested first):** `tags::Filter` (`#tags @people` read once; `shows`), `Listing`
  reading `@` with it; `views_file` (read, `on(board)`, `with_view`, `with_board_renamed`,
  `problem`); `board_view::filtered` (in place of `tagged`, the cards' unsaid parts); the
  board's people and tags for Filter ▸ (`board_view::people`, `tags::by_use`); the window's view
  per board in `windows.json`.
- **app:** the breadcrumb's slot and its menu, Filter ▸ in the task menu, the column menu and a
  right-click on the board, `save as view…` and its field, ⌃0 to ⌃9 on a board (`Scope::Board`),
  Edit views.yml… (`Location::ViewsFile`, as Edit repos.yml).
- **cli / mcp:** `@` in `oyez task list` and `list_tasks`'s `query`; `oyez check` reads
  `views.yml`.
