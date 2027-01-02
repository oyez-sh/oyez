//! What a window shows when it opens (decisions.md §6): the workspace (a board, or a task's
//! space), with the sidebar's boards, the breadcrumb and the status bar around it.

use std::path::{Path, PathBuf};

use gpui::{
    App, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement, Pixels, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, relative,
};
use oyez_core::task::TaskId;
use oyez_core::windows::{self, Location};

use crate::agents_model::AgentsModel;
use crate::board::DraggedTask;
use crate::chrome::{Chrome, Slot};
use crate::dot::{DotState, dot};
use crate::first_run::{FirstRun, VaultReady};
use crate::notices::{About, Lands, Notice};
use crate::theme::{colour, layout, text};
use crate::trouble::{Act, Action};
use crate::workspace::{Note, Workspace};
use oyez_core::agents::Lit;
use oyez_core::sync::{self, Said};
use oyez_core::task_folder::Folder;
use oyez_core::{code_state, first_task};
use std::rc::Rc;

/// A window on the vault at `root`, where it last was (a board or a space) or on the first board;
/// `note` (why something is off at launch, like the shell integration) joins the status bar. The
/// vault is read before the window first draws, so no frame waits on it.
pub fn board_window(root: &Path, note: Option<String>, window: &mut Window, cx: &mut Context<Chrome>) -> Chrome {
    let mut notes: Vec<SharedString> = note.into_iter().map(SharedString::from).collect();
    // The vault, opened once for the app (several vaults): its files, agents, git and code.
    let index = crate::vaults::open(root, cx);
    crate::vaults::showing(index, cx);
    let open = &cx.global::<crate::vaults::Vaults>().all()[index];
    let (model, committer, code, machine) =
        (open.model.clone(), open.git.clone(), open.code.clone(), open.machine.clone());
    notes.extend(open.notes.iter().cloned());
    let root = model.read(cx).root().to_path_buf();
    // The vault's changes committed as they settle (decisions.md §12); held by the status bar,
    // which says what could not be.
    cx.observe(&committer, |_, _, cx| cx.notify()).detach();
    // The window to the front: the vault syncs (at most once in a while).
    let focused = committer.clone();
    cx.observe_window_activation(window, move |_, window, cx| {
        let active = window.is_window_active();
        focused.update(cx, |committer, cx| committer.activated(active, cx));
    })
    .detach();
    cx.observe(&code, |_, _, cx| cx.notify()).detach();
    // Its workspace: the one it had if this window showed it before, its spaces still running;
    // else a new one where this window was. What agents ask of its spaces comes to it.
    let shown = cx.global::<crate::vaults::Vaults>().all()[index].workspace.clone();
    let workspace = match shown {
        // Made behind (a task landed in it) or shown before: its place, and what waited to ask.
        Some((_, workspace)) => {
            let showing = workspace.clone();
            window.defer(cx, move |window, cx| showing.update(cx, |w, cx| w.shown(window, cx)));
            workspace
        }
        None => {
            // Where it was, unreadable: it opens on the first board, as a vault never shown does.
            let start = windows::load(&root).ok().and_then(|saved| saved.into_iter().next());
            let workspace = cx.new(|cx| Workspace::new(model.clone(), machine, start, window, cx));
            if let Some(open) = cx.global_mut::<crate::vaults::Vaults>().get_mut(index) {
                open.workspace = Some((window.window_handle(), workspace.clone()));
            }
            workspace
        }
    };
    // The slots read the workspace, its board and the vault: the chrome draws again when they change.
    let board = workspace.read(cx).board().clone();
    cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
    cx.observe(&board, |_, _, cx| cx.notify()).detach();
    cx.observe(&model, |_, _, cx| cx.notify()).detach();
    let agents = model.read(cx).agents().clone();
    cx.observe(&agents, |_, _, cx| cx.notify()).detach();

    let main: Slot = {
        let workspace = workspace.clone();
        Box::new(move |_, _| workspace.clone().into_any_element())
    };
    // The vault switcher at the sidebar's top (decisions.md §4 Several vaults).
    let switcher = cx.new(crate::switcher::Switcher::new);
    let adding = workspace.clone();
    cx.subscribe_in(&switcher, window, move |_, _, event: &crate::switcher::SwitcherEvent, window, cx| match event {
        crate::switcher::SwitcherEvent::AddVault => adding.update(cx, |w, cx| w.open_add_vault(window, cx)),
        crate::switcher::SwitcherEvent::OpenFolder => {
            // The system's panel; New Folder in it makes an empty one, made a vault.
            let options = gpui::PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
            let asked = cx.prompt_for_paths(options);
            window
                .spawn(cx, async move |cx| {
                    let picked = asked.await.ok().and_then(Result::ok).flatten().and_then(|mut paths| paths.pop());
                    if let Some(folder) = picked {
                        let _ = cx.update(|window, cx| crate::vaults::open_folder(folder, window, cx));
                    }
                })
                .detach();
        }
        crate::switcher::SwitcherEvent::Remove(path) => {
            adding.update(cx, |w, cx| w.open_remove_vault(path, window, cx))
        }
    })
    .detach();
    // The task's title or the board's name in it, renamed where it is said; a board's menu.
    let title = cx.new(|cx| crate::crumb_title::CrumbTitle::new(workspace.clone(), cx));
    let board_menu = cx.new(|_| crate::board_menu::BoardMenu::new(workspace.clone(), title.clone()));
    cx.subscribe(&title, {
        // Weak: the menu holds the title, which holds this; a strong hold would keep the vault's
        // workspace, and the programs in its spaces, alive past its removal.
        let board_menu = board_menu.downgrade();
        move |_, _, asked: &crate::crumb_title::BoardMenuAsked, cx| {
            let _ = board_menu.update(cx, |menu, cx| menu.open(asked.0.clone(), asked.1, cx));
        }
    })
    .detach();
    // The board rows, as a drag among them to reorder them needs them (`oyez-board`).
    let board_rows = cx.new(|_| crate::reorder::Rows::default());
    cx.observe(&board_rows, |_, _, cx| cx.notify()).detach();
    let sidebar: Slot = {
        let (model, workspace, board_menu) = (model.clone(), workspace.clone(), board_menu.clone());
        Box::new(move |_, cx| {
            let shown = workspace.read(cx).board().read(cx).board().map(String::from);
            let names: Vec<String> = model.read(cx).vault().boards().map(|b| b.name().to_string()).collect();
            // Every board's agents, in one pass.
            let model_entity = model.clone();
            let model = model.read(cx);
            let vault = model.vault();
            let dots = model.agents().read(cx).agents().dots_by(|task| vault.board_of(task).map(String::from));
            let count = names.len();
            board_rows.read(cx).count(count);
            let entries = names.into_iter().enumerate().map(|(at, name)| {
                let selected = shown.as_deref() == Some(name.as_str());
                let (workspace, open, selector) = (workspace.clone(), name.clone(), format!("sidebar-{name}"));
                let lit = dots.get(&name).cloned().unwrap_or_default();
                let lights = board_dots(&name, &lit, cx);
                let rows = board_rows.read(cx);
                let ground = if selected { colour::SELECTED } else { colour::GROUND };
                let copy = BoardCopy { name: name.clone().into(), lit, selected, width: rows.width(at) };
                let dragged = board_rows.downgrade();
                board_row(name.clone().into(), selected, lights)
                    .id(SharedString::from(selector.clone()))
                    .debug_selector(move || selector)
                    .relative()
                    .cursor_pointer()
                    .when(selected, |entry| entry.bg(colour::SELECTED))
                    // A task dragged from the board shown lands on another: ringed in blue while it
                    // is over it (`oyez-move-to-board`). Its own board is no place to go.
                    .border_color(gpui::transparent_black())
                    .when(!selected, |entry| {
                        let (workspace, board) = (workspace.clone(), name.clone());
                        entry.drag_over::<DraggedTask>(|style, _, _, _| style.border_color(colour::YOU)).on_drop(
                            move |dragged: &DraggedTask, _, cx| {
                                workspace.update(cx, |w, cx| w.move_to_board(&dragged.id, &board, cx))
                            },
                        )
                    })
                    .on_click(move |_, window, cx| workspace.update(cx, |w, cx| w.open_board(&open, window, cx)))
                    .on_mouse_down(gpui::MouseButton::Right, {
                        let (board_menu, board) = (board_menu.clone(), name.clone());
                        move |event: &gpui::MouseDownEvent, _, cx| {
                            board_menu.update(cx, |menu, cx| menu.open(board.clone(), event.position, cx));
                            cx.stop_propagation();
                        }
                    })
                    // Dragged up or down among the others, it takes another place, its key with it.
                    .on_drag(DraggedBoard(name.clone().into()), move |_, _, _, cx| {
                        start_board_drag(&dragged, copy.clone(), at, cx)
                    })
                    .child(rows.measure(at))
                    .when(rows.dragging() == Some(at), |entry| {
                        entry.child(crate::reorder::veil(gpui::Hsla::from(ground), "board-veil"))
                    })
                    .children(rows.line(at, count).map(|over| crate::reorder::line(over, "board-landing")))
            });
            let (over, dropped) = (board_rows.clone(), board_rows.clone());
            let (placed, reordered) = (model_entity.clone(), model_entity.clone());
            let boards = div()
                .mt(px(layout::SWITCHER_BELOW))
                .flex()
                .flex_col()
                .on_drag_move(move |event: &gpui::DragMoveEvent<DraggedBoard>, _, cx| {
                    // Where it is now: a board may have come or gone since it was picked up.
                    let board = event.drag(cx).0.clone();
                    let Some(from) = placed.read(cx).vault().boards().position(|b| *b.name() == *board) else { return };
                    over.update(cx, |rows, cx| {
                        if rows.over(from, event.event.position, event.bounds) {
                            cx.notify();
                        }
                    });
                })
                .on_drop(move |dragged: &DraggedBoard, _, cx| {
                    let slot = dropped.update(cx, |rows, cx| {
                        cx.notify();
                        rows.drop()
                    });
                    if let Some(slot) = slot {
                        reordered.update(cx, |model, cx| model.move_board(&dragged.0, slot, cx));
                    }
                })
                .children(entries);
            div()
                .flex()
                .flex_col()
                .text_size(px(text::BODY))
                .child(switcher.clone())
                .child(boards)
                .child(board_menu.clone())
                .into_any_element()
        })
    };
    let breadcrumb: Slot = {
        let workspace = workspace.clone();
        Box::new(move |_, cx| breadcrumb(&workspace, &title, cx))
    };
    let actions: Slot = {
        let workspace = workspace.clone();
        Box::new(move |_, cx| {
            let Location::Space(task) = workspace.read(cx).current().clone() else { return div().into_any_element() };
            let Some(space) = workspace.read(cx).space(&task).cloned() else { return div().into_any_element() };
            let open = space.read(cx).task_file().is_some();
            let toggle =
                crate::chrome::toggle_button("toggle-task-file", "icons/file.svg", open, move |_, window, cx| {
                    space.update(cx, |space, cx| space.toggle_task_file(window, cx))
                });
            crate::hints::hinted(toggle, "toggle-task-file", crate::keymap::Command::ShowTaskFile).into_any_element()
        })
    };
    // Where a link under ⌘ goes, said in place of the branch.
    crate::pointed::redraws(cx);
    // What needs you, as notices at the window's bottom right (`oyez-notice`).
    let notices: Slot = {
        let (workspace, model, committer, notes) = (workspace.clone(), model.clone(), committer.clone(), notes.clone());
        Box::new(move |window, cx| {
            let notices = needs_you(&workspace, &model, &committer, &notes, cx);
            // Above the foot of the pane under them, so its words and links stay clear.
            let lifted = workspace.read(cx).foot_under_notices(cx);
            crate::notices::stack(notices, workspace.entity_id(), window, cx)
                .map(|stack| {
                    div().when(lifted, |lift| lift.pb(px(layout::HOOKS_FOOT_HEIGHT))).child(stack).into_any_element()
                })
                .unwrap_or_else(|| div().into_any_element())
        })
    };
    let status: Slot = Box::new(move |window, cx| {
        let here = workspace.read(cx).current().task().cloned();
        let folder = here.and_then(|task| workspace.read(cx).folder(&task).cloned());
        // A clone under way, at the left after the agents.
        let cloning = folder.iter().flat_map(|folder| folder.cloning.iter()).map(|repo| {
            let name = repo.rsplit('/').next().unwrap_or(repo);
            div().text_color(colour::TEXT_SECONDARY).child(SharedString::from(format!("cloning {name}\u{2026}")))
        });
        let noted = workspace.read(cx).note().cloned().and_then(|note| note_element(note, &workspace));
        let synced = committer.read(cx).said().and_then(|said| sync_element(said, &workspace));
        // In a space: its worktrees' branches, and how they stand (`task/x · 2 ahead · 1 behind main`).
        let here = workspace.read(cx).current().task().cloned();
        let link = crate::pointed::said(window, cx);
        let code_lines = here
            .as_ref()
            .filter(|_| link.is_none())
            .map(|task| code_state::status_words(code.read(cx).of(task)))
            .unwrap_or_default()
            .into_iter()
            .map(|words| div().debug_selector(|| "code-state".into()).text_color(colour::TEXT_SECONDARY).child(words));
        div()
            .flex_1()
            .flex()
            .flex_wrap()
            .gap(px(layout::STATUS_BAR_GAP))
            .children(agents_line(&workspace, cx))
            .children(cloning)
            // At its right, together: the space's code, the sync, what was just done. A link's
            // place takes what room the line has left and no more, so the bar stays one line.
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .items_center()
                    .gap(px(layout::STATUS_BAR_GAP))
                    .when(link.is_some(), |right| right.flex_1().flex_basis(px(0.)).min_w_0().justify_end())
                    .children(link)
                    .children(code_lines)
                    .children(synced)
                    .children(noted)
                    .children(crate::whats_new::element(window, cx))
                    .children(crate::updates::quiet_element(window, cx)),
            )
            .into_any_element()
    });
    Chrome {
        main: Some(main),
        sidebar: Some(sidebar),
        breadcrumb: Some(breadcrumb),
        actions: Some(actions),
        status: Some(status),
        notices: Some(notices),
        padded: false,
        ..Chrome::default()
    }
}

/// A window at the first run (no vault yet), offering `suggested` as where the vault goes. Once a
/// vault is made or cloned, this Mac remembers it in `settings` and the window becomes its board
/// window.
pub fn first_run_window(
    suggested: PathBuf,
    settings: Option<PathBuf>,
    home: Option<PathBuf>,
    note: Option<String>,
    window: &mut Window,
    cx: &mut Context<Chrome>,
) -> Chrome {
    let first_run = cx.new(|cx| FirstRun::new(&suggested, settings, home, window, cx));
    window.focus(&first_run.focus_handle(cx), cx);
    cx.subscribe_in(&first_run, window, move |_, _, ready: &VaultReady, window, cx| {
        let (root, note) = (ready.root.clone(), [note.clone(), ready.note.clone()]);
        // After this event is handled: the first run's own window is replaced under it.
        window.defer(cx, move |window, cx| {
            let note = note.into_iter().flatten().collect::<Vec<_>>().join(" \u{b7} ");
            let note = (!note.is_empty()).then_some(note);
            window.replace_root(cx, |window, cx| board_window(&root, note, window, cx));
        });
    })
    .detach();
    let main: Slot = Box::new(move |_, _| first_run.clone().into_any_element());
    Chrome { main: Some(main), padded: false, bare: true, ..Chrome::default() }
}

/// What needs you in this window, oldest first, each a notice (`oyez-notice`): what the
/// vault, its git, its files, the space and the task's folder could not do; what the app as a
/// whole could not (its vaults, its agents, an update, a crash); a move a hook stopped, here or in
/// another vault; what a note says did not happen.
fn needs_you(
    workspace: &Entity<Workspace>,
    model: &Entity<crate::vault_model::VaultModel>,
    committer: &Entity<crate::vault_git::Committer>,
    notes: &[SharedString],
    cx: &App,
) -> Vec<Notice> {
    use oyez_core::words::Trouble;
    let mut notices = Vec::new();
    let said = |words: &SharedString| Trouble::new(words.to_string());
    notices.extend(notes.iter().enumerate().map(|(at, note)| Notice::new(format!("launch-note-{at}"), said(note))));
    let vault = model.read(cx);
    notices.extend(vault.trouble().map(|words| Notice::new("vault-trouble", said(&words))));
    // The vault's files it cannot use as written: the first, and Open, where it is fixed.
    if let Some((words, file)) = vault.problems().zip(vault.problem_file().map(Path::to_path_buf)) {
        let to = workspace.clone();
        let open: Act = Rc::new(move |window, cx| to.update(cx, |w, cx| w.open_vault_path(&file, window, cx)));
        notices.push(Notice::new("vault-problems", said(&words)).action(Action::new("Open", open)));
    }
    notices.extend(committer.read(cx).trouble().map(|trouble| Notice::new("commit-trouble", trouble)));
    match committer.read(cx).said() {
        Some(Said::Failed(trouble)) => notices.push(Notice::new("sync-trouble", trouble)),
        Some(conflict @ Said::Conflict { .. }) => {
            notices.push(Notice::new("sync-trouble", Trouble::new(conflict.words())))
        }
        _ => {}
    }
    notices.extend(workspace.read(cx).trouble().map(|trouble| Notice::new("workspace-trouble", trouble)));
    if let Some((trouble, then)) = crate::vaults::trouble(cx) {
        let mut notice = Notice::new("app-trouble", trouble.clone());
        if let Some(then) = then {
            let action = then.action.boxed_clone();
            let act: Act = Rc::new(move |window, cx| window.dispatch_action(action.boxed_clone(), cx));
            notice = notice.action(Action::new(then.label, act));
        }
        notices.push(notice);
    }
    notices.extend(crate::updates::failed_notice(cx));
    notices.extend(crash_notice(cx));
    notices.extend(stopped_elsewhere_notices(cx));
    // The space shown: what it could not do, its task's folder, the repos it has no clone of.
    let here = workspace.read(cx).current().clone();
    let space = match &here {
        Location::Space(task) => workspace.read(cx).space(task).cloned(),
        _ => None,
    };
    // About the space shown, where you are: a click on them opens nothing (`notices::About`).
    notices.extend(
        space.and_then(|space| space.read(cx).trouble(cx)).map(|words| Notice::new("space-trouble", said(&words))),
    );
    if let Some((task, folder)) =
        here.task().and_then(|task| Some((task.clone(), workspace.read(cx).folder(task)?.clone())))
    {
        notices.extend(folder.troubles.iter().enumerate().map(|(at, trouble)| {
            let (workspace, task) = (workspace.clone(), task.clone());
            let again: Act = Rc::new(move |_, cx| workspace.update(cx, |w, cx| w.remake_folder(&task, cx)));
            Notice::new(format!("folder-trouble-{at}"), trouble.clone()).action(Action::new("Try again", again))
        }));
        notices.extend(missing_notices(workspace, &task, &folder));
    }
    notices.extend(vault.unassigned().map(|words| Notice::new("unassigned", said(&words))));
    notices.extend(workspace.read(cx).note().cloned().and_then(|note| note_notice(note, workspace, cx)));
    // A move a hook stopped, wherever you are in this vault: the board, any space (`oyez-notice`).
    let fixing = workspace.read(cx).all_fixing();
    notices.extend(fixing.iter().filter_map(|task| stopped_notice(workspace, task, cx)));
    notices
}

/// `notice`, about `task`, a click on it landing where `notices::lands` says, `about` saying what
/// it is about from whether the task's space is the one shown.
fn about(
    notice: Notice,
    workspace: &Entity<Workspace>,
    task: &TaskId,
    about: impl FnOnce(bool) -> About,
    cx: &App,
) -> Notice {
    let here = workspace.read(cx).current() == &Location::Space(task.clone());
    let Some(lands) = crate::notices::lands(about(here)) else { return notice };
    let (workspace, task) = (workspace.clone(), task.clone());
    notice.opens(Rc::new(move |window, cx| workspace.update(cx, |w, cx| land(w, &task, lands, window, cx))))
}

/// A click on a notice about `task`, in its vault's workspace: its space opened, on its failure's
/// pane for a move a hook stopped.
fn land(workspace: &mut Workspace, task: &TaskId, lands: Lands, window: &mut Window, cx: &mut Context<Workspace>) {
    match lands {
        Lands::Task => workspace.open_task(task, window, cx),
        Lands::Failure => workspace.show_failure(task, window, cx),
    }
}

/// A failed move, as its notice follows it to its end (`oyez-notice`, `core::fixing`): every state
/// one shape, what is happening, then in grey the task and what failed, then at most one thing to
/// do. Stopped, `Send to <agent> ⇧⌘L` alone while its agent can have it, else Try again ⌘↵ and, for
/// a task it took back, Move anyway; then `<agent> is on it`, lime; the move again, violet; landed,
/// grey, for a moment. Closed, it is closed for all of it, until it fails again; not drawn where
/// its run's pane is on screen, which says it; a click on it shows that pane.
fn stopped_notice(workspace: &Entity<Workspace>, task: &TaskId, cx: &App) -> Option<Notice> {
    use crate::dot::DotState;
    use crate::notices::Mark;
    use oyez_core::fixing::Stage;
    let (fix, stage) = workspace.read(cx).fixing(task, cx)?;
    let said = oyez_core::fixing::said(&fix, &stage);
    let selector = format!("move-stopped-{task}");
    let mut notice = Notice::new(selector, oyez_core::words::Trouble::new(said.words))
        .kept_as(format!("{}-{}", fix.id, fix.failures))
        .turn(format!("{}-{}", fix.failures, stage.name()));
    if let Some(sub) = said.sub {
        notice = notice.sub(sub);
    }
    let notice = match &stage {
        Stage::Failed => match workspace.read(cx).failure_agent(task, cx) {
            Some(agent) => {
                let (sent, to_send) = (task.clone(), workspace.clone());
                let send: Act = Rc::new(move |_, cx| to_send.update(cx, |w, cx| w.send_failure(&sent, cx)));
                let key = crate::keymap::shown(crate::keymap::Command::SendFailure);
                notice.action(Action::new(oyez_core::say!("Send to {agent}"), send).key(key).selector("send"))
            }
            None => {
                let (retry, to_retry) = (task.clone(), workspace.clone());
                let again: Act =
                    Rc::new(move |window, cx| to_retry.update(cx, |w, cx| w.retry_move(&retry, window, cx)));
                let key = crate::keymap::shown(crate::keymap::Command::RetryMove);
                let notice = notice.action(Action::new("Try again", again).key(key));
                match fix.back {
                    true => {
                        let (anyway, to_move) = (task.clone(), workspace.clone());
                        let act: Act =
                            Rc::new(move |window, cx| to_move.update(cx, |w, cx| w.move_anyway(&anyway, window, cx)));
                        notice.action(Action::new("Move anyway", act))
                    }
                    false => notice,
                }
            }
        },
        Stage::OnIt => notice.mark(Mark::Dot(DotState::Thinking)),
        Stage::Retrying { .. } => notice.mark(Mark::Dot(DotState::Automating)),
        Stage::Landed { .. } => notice.mark(Mark::Landed).quiet(),
    };
    let run = workspace.read(cx).has_run(task);
    let on_screen = workspace.read(cx).run_on_screen(task, cx);
    let notice = notice.hidden(crate::notices::hidden(Some(About::Failure { here: true, run }), on_screen));
    Some(about(notice, workspace, task, |here| About::Failure { here, run }, cx))
}

/// What was just done, at the status bar's right, in grey: done (`export-md deleted`), or
/// copied (`copied`, then what, in the text's tone, `oyez-pane-names`). One with what did not
/// happen is a notice (`note_notice`).
fn note_element(note: Note, workspace: &Entity<Workspace>) -> Option<gpui::AnyElement> {
    let right = div().ml_auto().flex().items_center().gap(px(layout::STATUS_NOTE_GAP));
    match note {
        // A setting changed from outside Settings: what, in grey, then undo, in blue.
        Note::Set { said, .. } => {
            let workspace = workspace.clone();
            let undo = div()
                .id("setting-set-undo")
                .debug_selector(|| "setting-set-undo".into())
                .cursor_pointer()
                .text_color(colour::YOU)
                .hover(|link| link.text_color(colour::YOU_HOVER))
                .on_click(move |_, _, cx| workspace.update(cx, |w, cx| w.undo_set(cx)))
                .child("undo");
            Some(
                right
                    .debug_selector(|| "setting-set".into())
                    .gap(px(layout::STATUS_BAR_GAP))
                    .child(div().text_color(colour::TEXT_SECONDARY).child(said))
                    .child(div().text_color(colour::QUIET).child("\u{b7}"))
                    .child(undo)
                    .into_any_element(),
            )
        }
        Note::Done { said, failed: None } => Some(
            right
                .debug_selector(|| "delete-done".into())
                .text_color(colour::TEXT_SECONDARY)
                .child(said)
                .into_any_element(),
        ),
        Note::Copied { what } => Some(
            right
                .debug_selector(|| "copied".into())
                .gap(px(layout::STATUS_LINK_GAP))
                .text_color(colour::TEXT_SECONDARY)
                .child(div().flex_none().child("copied"))
                .child(
                    div()
                        .debug_selector(|| "copied-what".into())
                        .min_w_0()
                        .truncate()
                        .text_color(colour::TEXT)
                        .child(what),
                )
                .into_any_element(),
        ),
        Note::Done { failed: Some(_), .. } | Note::DeleteFailed { .. } => None,
    }
}

/// A note with what did not happen, as its notice: what was done, then why the rest was not
/// (`board core not renamed: board web already exists`); a delete that failed, with Try again
/// (`oyez-task-delete-failed`).
fn note_notice(note: Note, workspace: &Entity<Workspace>, cx: &App) -> Option<Notice> {
    use oyez_core::words::Trouble;
    match note {
        Note::Done { said, failed: Some(why) } => {
            Some(Notice::new("note-failed", Trouble::new(crate::notices::fact_then_why(&said, &why))))
        }
        Note::DeleteFailed { task, file, why } => {
            let again_in = workspace.clone();
            let again: Act = Rc::new(move |window, cx| again_in.update(cx, |w, cx| w.retry_delete(window, cx)));
            let words = format!("{}{why}", oyez_core::say!("couldn\u{2019}t move {file} to the Trash \u{b7} "));
            let notice = Notice::new("delete-failed", Trouble::new(words)).action(Action::new("Try again", again));
            Some(about(notice, workspace, &task, |here| About::Task { here }, cx))
        }
        Note::Done { failed: None, .. } | Note::Copied { .. } | Note::Set { .. } => None,
    }
}

/// What the status bar says of the vault's sync, at its right (`oyez-sync-states`), in grey; the
/// tasks a pull assigned to you, a link to the first. A conflict or a failure is a notice.
fn sync_element(said: Said, workspace: &Entity<Workspace>) -> Option<gpui::AnyElement> {
    if matches!(said, Said::Conflict { .. } | Said::Failed(_)) {
        return None;
    }
    let right = div()
        .debug_selector(|| "sync-said".into())
        .ml_auto()
        .flex()
        .items_center()
        .gap(px(layout::STATUS_BAR_GAP))
        .child(div().text_color(colour::TEXT_SECONDARY).child(said.words()));
    let Said::Pulled { assigned, .. } = said else { return Some(right.into_any_element()) };
    let Some(first) = assigned.first().and_then(|id| TaskId::parse(id).ok()) else {
        return Some(right.into_any_element());
    };
    let workspace = workspace.clone();
    Some(
        right
            .child(div().text_color(colour::QUIET).child("\u{b7}"))
            .child(
                div()
                    .id("sync-assigned")
                    .debug_selector(|| "sync-assigned".into())
                    .cursor_pointer()
                    .text_color(colour::YOU)
                    .hover(|link| link.text_color(colour::YOU_HOVER))
                    .on_click(move |_, window, cx| workspace.update(cx, |w, cx| w.open_task(&first, window, cx)))
                    .child(sync::assigned_words(assigned.len())),
            )
            .into_any_element(),
    )
}

/// A board row being dragged in the sidebar: its board, by name, so a board that appears during
/// the drag never moves in its stead.
#[derive(Clone, Debug)]
pub struct DraggedBoard(SharedString);

/// A dragged board row's copy, under the pointer: as its row draws, as wide.
#[derive(Clone)]
struct BoardCopy {
    name: SharedString,
    lit: Vec<Lit>,
    selected: bool,
    width: Option<Pixels>,
}

impl Render for BoardCopy {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lights = crate::dot::agent_dots(&format!("board-copy-dot-{}", self.name), &self.lit, cx.reduce_motion());
        board_row(self.name.clone(), self.selected, lights)
            .when_some(self.width, |copy, width| copy.w(width))
            .bg(colour::SHEET)
            .border_color(colour::HAIRLINE)
            .font_family(text::FAMILY)
            .text_size(px(text::BODY))
            .line_height(relative(text::LINE_HEIGHT))
    }
}

/// A board's row in the sidebar, as the row and its dragged copy both draw it: its name, its
/// agents' dots at the right, its ring (coloured by each) taken from its padding, so it is as
/// tall as drawn.
fn board_row(name: SharedString, selected: bool, lights: gpui::AnyElement) -> gpui::Div {
    let (pad_y, pad_x) = layout::SIDEBAR_ITEM_PAD;
    div()
        .flex()
        .items_center()
        .gap(px(layout::SIDEBAR_ITEM_GAP))
        .py(px(pad_y - layout::HAIRLINE))
        .px(px(pad_x - layout::HAIRLINE))
        .rounded(px(layout::RADIUS))
        .border(px(layout::HAIRLINE))
        .text_color(if selected { colour::TEXT } else { colour::TEXT_SECONDARY })
        .child(name)
        .child(div().ml_auto().child(lights))
}

/// Starts dragging the board row at `at`: veiled where it is, its copy under the pointer.
fn start_board_drag(
    rows: &gpui::WeakEntity<crate::reorder::Rows>,
    copy: BoardCopy,
    at: usize,
    cx: &mut App,
) -> Entity<BoardCopy> {
    let copy = cx.new(|_| copy);
    let _ = rows.update(cx, |rows, cx| {
        rows.start(at);
        cx.notify();
    });
    // However the drag ends (a drop, Escape, a release anywhere), its copy goes.
    let rows = rows.clone();
    cx.observe_release(&copy, move |_, cx| {
        let _ = rows.update(cx, |rows, cx| {
            rows.end();
            cx.notify();
        });
    })
    .detach();
    copy
}

/// A board's agents in the sidebar: a dot each, working ones first (decisions.md §7).
fn board_dots(board: &str, lit: &[Lit], cx: &App) -> gpui::AnyElement {
    crate::dot::agent_dots(&format!("sidebar-dot-{board}"), lit, cx.reduce_motion())
}

/// What the status bar says of a vault's agents: how many work, how many wait on you; nothing of
/// what is none.
pub fn agents_said(agents: &Entity<AgentsModel>, cx: &App) -> (Option<String>, Option<String>) {
    let (working, waiting) = agents.read(cx).agents().counts();
    let working = match working {
        0 => None,
        1 => Some("1 agent working".to_string()),
        n => Some(format!("{n} agents working")),
    };
    (working, (waiting > 0).then(|| format!("{waiting} waiting on you")))
}

/// `oyez hit a bug last time`, with Show report and Report it, once after a panic
/// (`crate::crashes`); closed, it is not said again either.
fn crash_notice(cx: &App) -> Option<Notice> {
    crate::crashes::notice(cx)?;
    let show: Act = Rc::new(|_, cx| crate::crashes::dismiss(cx));
    let report: Act = Rc::new(|_, cx| crate::crashes::report_it(cx));
    let words = oyez_core::words::Trouble::new(oyez_core::say!("oyez hit a bug last time."));
    let notice = Notice::new("crash-notice", words).action(Action::new("Show report", show));
    Some(notice.action(Action::new("Report it", report)).closing(Rc::new(|_, cx| crate::crashes::forget(cx))))
}

/// Moves a hook stopped in the vaults not shown: each vault's name, the task, and what failed.
#[cfg(test)]
pub fn stopped_elsewhere_words(cx: &App) -> Vec<(String, oyez_core::task::TaskId, String)> {
    stopped_elsewhere(cx).into_iter().map(|elsewhere| (elsewhere.name, elsewhere.task, elsewhere.failed)).collect()
}

/// A move a hook stopped in a vault not shown.
struct Elsewhere {
    /// Its vault's name, and its folder, to go there.
    name: String,
    root: PathBuf,
    task: TaskId,
    /// What failed (`tests failed: exit 3`).
    failed: String,
    /// Whether its run's pane is kept, to show.
    run: bool,
}

/// As `stopped_elsewhere_words`, with each vault's folder, to go there.
fn stopped_elsewhere(cx: &App) -> Vec<Elsewhere> {
    let Some(vaults) = cx.try_global::<crate::vaults::Vaults>() else { return Vec::new() };
    let shown = vaults.shown().map(|open| open.root.clone());
    let mut said = Vec::new();
    for open in vaults.all().iter().filter(|open| Some(&open.root) != shown.as_ref()) {
        let Some((_, workspace)) = &open.workspace else { continue };
        let name = crate::vaults::display_name(&open.root, cx);
        for (task, stopped) in workspace.read(cx).all_stopped() {
            let (root, run) = (open.root.clone(), workspace.read(cx).has_run(task));
            said.push(Elsewhere { name: name.clone(), root, task: task.clone(), failed: stopped.failed(), run });
        }
    }
    said.sort_by(|a, b| (&a.name, &a.task).cmp(&(&b.name, &b.task)));
    said
}

/// In the vault shown, each move a hook stopped in another vault, as a notice: its vault and task,
/// what failed; Open goes there, onto the failure's pane as Show output does (no failure is said
/// only where you are not looking), and so does a click on it.
fn stopped_elsewhere_notices(cx: &App) -> Vec<Notice> {
    stopped_elsewhere(cx)
        .into_iter()
        .map(|Elsewhere { name, root, task, failed, run }| {
            let words = oyez_core::words::Trouble::new(format!("{name} \u{b7} {task}: {failed}"));
            let selector = format!("stopped-elsewhere-{task}");
            let go = |lands: Lands| -> Act {
                let (root, task) = (root.clone(), task.clone());
                Rc::new(move |window, cx| {
                    crate::vaults::switch(&root, window, cx);
                    let open = cx.try_global::<crate::vaults::Vaults>().and_then(|vaults| {
                        let at = vaults.find(&root)?;
                        vaults.get(at)?.workspace.clone()
                    });
                    if let Some((_, workspace)) = open {
                        workspace.update(cx, |workspace, cx| land(workspace, &task, lands, window, cx));
                    }
                })
            };
            let notice = Notice::new(selector, words).action(Action::new("Open", go(Lands::Failure)));
            match crate::notices::lands(About::Failure { here: false, run }) {
                Some(lands) => notice.opens(go(lands)),
                None => notice,
            }
        })
        .collect()
}

/// The status bar's line: "● 3 agents working · ● 1 waiting on you", the blue part the way to what
/// waits (as ⇧⌘U).
fn agents_line(workspace: &Entity<Workspace>, cx: &App) -> Option<gpui::AnyElement> {
    let agents = workspace.read(cx).model().read(cx).agents().clone();
    let (working, waiting) = agents_said(&agents, cx);
    if working.is_none() && waiting.is_none() {
        // No agent connected, and none heard from: said, with the way to connect one; in the first
        // task's space, whose work is your agent's, as what comes first.
        let heard = agents.read(cx).agents().each().next().is_some();
        let first = workspace.read(cx).current().task().is_some_and(|task| task.as_str() == first_task::ID);
        return (crate::settings_view::connected(cx) == Some(false) && !heard).then(|| no_agents(first));
    }
    let reduce_motion = cx.reduce_motion();
    let part = |text: String, state: DotState, id: &'static str| {
        div().flex().items_center().gap(px(layout::STATUS_DOT_GAP)).child(dot(state, id, reduce_motion)).child(text)
    };
    let mut parts: Vec<gpui::AnyElement> = Vec::new();
    parts.extend(working.map(|text| {
        part(text, DotState::Thinking, "status-dot-working")
            .debug_selector(|| "agents-working".into())
            .into_any_element()
    }));
    parts.extend(waiting.map(|text| {
        part(text, DotState::Waiting, "status-dot-waiting")
            .id("agents-waiting")
            .debug_selector(|| "agents-waiting".into())
            .text_color(colour::YOU)
            .cursor_pointer()
            .on_click(|_, window, cx| window.dispatch_action(Box::new(crate::workspace::NextWaiting), cx))
            .into_any_element()
    }));
    let mut line = div().flex().items_center().gap(px(layout::STATUS_BAR_GAP));
    for (at, part) in parts.into_iter().enumerate() {
        if at > 0 {
            line = line.child(div().text_color(colour::QUIET).child("\u{b7}"));
        }
        line = line.child(part);
    }
    Some(line.into_any_element())
}

/// `no agents connected · connect` (`oyez-empty-first-run`), or in the first task's space
/// `connect an agent first · connect` (`oyez-set-up-connect`): connect opens Settings, on Agents.
fn no_agents(first: bool) -> gpui::AnyElement {
    let connect = div()
        .id("agents-connect")
        .debug_selector(|| "agents-connect".into())
        .cursor_pointer()
        .text_color(colour::YOU)
        .hover(|style| style.text_color(colour::YOU_HOVER))
        .on_click(|_, window, cx| window.dispatch_action(Box::new(crate::settings_view::OpenSettings), cx))
        .child("connect");
    let (selector, said, tone) = match first {
        true => ("agents-connect-first", "connect an agent first", colour::TEXT),
        false => ("agents-none", "no agents connected", colour::TEXT_SECONDARY),
    };
    div()
        .debug_selector(move || selector.into())
        .flex()
        .items_center()
        .gap(px(layout::STATUS_BAR_GAP))
        .text_color(tone)
        .child(said)
        .child(div().text_color(colour::QUIET).child("\u{b7}"))
        .child(connect)
        .into_any_element()
}

/// A task's repos not on this Mac and not being cloned, each as a notice with what to do: Link a
/// folder, Clone (decisions.md §5).
fn missing_notices(workspace: &Entity<Workspace>, task: &TaskId, folder: &Folder) -> Vec<Notice> {
    let notices = folder.missing.iter().filter(|repo| !folder.cloning.contains(*repo));
    notices
        .map(|repo| {
            let action = |label: &'static str, cloning: bool| {
                let (workspace, task, repo) = (workspace.clone(), task.clone(), repo.clone());
                let act: Act = Rc::new(move |window, cx| {
                    workspace.update(cx, |workspace, cx| match cloning {
                        true => workspace.ask_to_clone(&task, &repo, window, cx),
                        false => workspace.ask_to_link(&task, &repo, window, cx),
                    })
                });
                Action::new(label, act)
            };
            let words = oyez_core::say!("{} is not on this Mac", oyez_core::words::repo(repo));
            Notice::new(format!("missing-{repo}"), oyez_core::words::Trouble::new(words))
                .action(action("Link a folder", false))
                .action(action("Clone", true))
        })
        .collect()
}

/// Where you are: on a board, its name and how many tasks; in a space, `board / task title · column`
/// (the title renamed with a click), and on its file `board / board.yml`, the board a way back to it.
fn breadcrumb(
    workspace: &Entity<Workspace>,
    title: &Entity<crate::crumb_title::CrumbTitle>,
    cx: &mut gpui::App,
) -> gpui::AnyElement {
    let here = workspace.read(cx).current().clone();
    let board_view = workspace.read(cx).board().read(cx);
    let Some(board) = board_view.board().map(String::from) else { return div().into_any_element() };
    match here {
        Location::Board(_) => board_crumb(workspace, title, cx),
        Location::Done(_) => timeline_crumb(workspace, &board, cx),
        // The vault's, not the board's: its name alone.
        Location::ReposFile(_) => {
            div().debug_selector(|| "crumb-repos-file".into()).child(oyez_core::repos_file::FILE).into_any_element()
        }
        Location::ViewsFile(_) => {
            div().debug_selector(|| "crumb-views-file".into()).child(oyez_core::views_file::FILE).into_any_element()
        }
        Location::Space(_) | Location::BoardFile(_) => {
            // A task's title, or the board's file.
            let title = match here.task() {
                Some(_) => title.clone().into_any_element(),
                None => div().debug_selector(|| "crumb-board-file".into()).child("board.yml").into_any_element(),
            };
            // A task's column, after its title, as the board's header says it (`oyez-space-status`):
            // a fact, never cut, so the title gives way first.
            let vault = workspace.read(cx).model().read(cx).vault();
            let column = here.task().and_then(|task| vault.find(task).ok()).map(|(board, task)| {
                let column = board.column_of(task).to_string();
                let selector = format!("crumb-column-{column}");
                [
                    div().flex_none().text_color(colour::QUIET).child("\u{b7}").into_any_element(),
                    div()
                        .debug_selector(move || selector)
                        .flex_none()
                        .text_color(colour::TEXT_SECONDARY)
                        .child(SharedString::from(column))
                        .into_any_element(),
                ]
            });
            let board_selector = format!("crumb-{board}");
            let (workspace, open) = (workspace.clone(), board.clone());
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .gap(px(layout::BREADCRUMB_GAP))
                .child(
                    div()
                        .id("crumb-board")
                        .debug_selector(move || board_selector)
                        .cursor_pointer()
                        .text_color(colour::TEXT_SECONDARY)
                        .on_click(move |_, window, cx| workspace.update(cx, |w, cx| w.open_board(&open, window, cx)))
                        .flex_none()
                        .child(SharedString::from(board)),
                )
                .child(div().flex_none().text_color(colour::QUIET).child("/"))
                .child(title)
                .children(column.into_iter().flatten())
                .into_any_element()
        }
    }
}

/// The done timeline's breadcrumb (`oyez-done-timeline`): its board (back to it), its last
/// column, the range (a click opens its menu, `oyez-done-range`), how many tasks.
/// A board's title (`oyez-board-view`, `oyez-board-tag`, `oyez-new-view`): its name, renamed where
/// it is said; then, once it has views or a filter, a quiet `/` and what it shows with its `▾` (the
/// views menu, under the pointer or on a click); how many tasks, of how many when filtered; and a
/// filter not saved offers `save as view…` and `clear`, in blue, or its name field while saved.
fn board_crumb(
    workspace: &Entity<Workspace>,
    title: &Entity<crate::crumb_title::CrumbTitle>,
    cx: &mut gpui::App,
) -> gpui::AnyElement {
    use oyez_core::board_view::Crumb;
    let board = workspace.read(cx).board().clone();
    let (crumb, count, all, saving) = {
        let view = board.read(cx);
        let here = view.has_views(cx);
        let crumb = oyez_core::board_view::crumb(view.view(), view.filter(), here);
        let saving = view.saving().map(|(field, every)| (field.clone(), every));
        (crumb, view.task_count(), view.all_tasks(), saving)
    };
    let (tasks, count_selector) = match crumb {
        Crumb::View(_) | Crumb::Filter(_) => {
            (format!("{count} of {}", oyez_core::words::count(all, "task")), format!("crumb-count-{count}-of-{all}"))
        }
        Crumb::Plain | Crumb::AllTasks => (oyez_core::words::count(count, "task"), format!("crumb-count-{count}")),
    };
    // A click, not the title bar's drag of the window.
    let link = |selector: &'static str, words: &'static str| {
        div()
            .id(selector)
            .debug_selector(move || selector.into())
            .flex_none()
            .cursor_pointer()
            .text_color(colour::YOU)
            .hover(|style| style.text_color(colour::YOU_HOVER))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(words)
    };
    let shown = match &crumb {
        Crumb::Plain => None,
        Crumb::AllTasks => Some("all tasks".to_string()),
        Crumb::View(name) => Some(name.clone()),
        Crumb::Filter(filter) => Some(filter.clone()),
    };
    let slot = shown.map(|shown| {
        let menu = board.update(cx, |view, cx| view.views_menu_element(cx));
        let (hovering, opening) = (board.clone(), board.clone());
        div()
            .flex_none()
            .relative()
            .child(
                div()
                    .id("crumb-view")
                    .debug_selector(|| "crumb-view".into())
                    .cursor_pointer()
                    .flex()
                    .gap(px(layout::VIEW_CHEVRON_GAP))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_hover(move |hovered, _, cx| {
                        hovering.update(cx, |view, cx| view.hover_views_menu(Some(*hovered), None, cx))
                    })
                    .on_click(move |_, _, cx| opening.update(cx, |view, cx| view.open_views_menu(cx)))
                    .child(SharedString::from(shown))
                    .child(div().text_color(colour::TEXT_SECONDARY).child("\u{25be}")),
            )
            .children(menu.map(|menu| {
                gpui::deferred(
                    div().absolute().top(px(layout::TIMELINE_MENU_BELOW + text::BODY)).left(px(-10.0)).child(menu),
                )
                .with_priority(2)
            }))
    });
    let filtered = matches!(crumb, Crumb::Filter(_));
    let after: Vec<gpui::AnyElement> = match (filtered, saving) {
        (false, _) => Vec::new(),
        (true, Some((field, every_board))) => {
            let (switching, leaving) = (board.clone(), board.clone());
            vec![
                crate::form::field_box(true)
                    .debug_selector(|| "view-name".into())
                    // Escape is the field's: nothing saved, the filter kept.
                    .capture_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            leaving.update(cx, |view, cx| view.leave_saving(window, cx));
                            cx.stop_propagation();
                        }
                    })
                    .flex_none()
                    .w(px(layout::VIEW_NAME_WIDTH))
                    .h(px(layout::VIEW_NAME_HEIGHT))
                    .px(px(layout::VIEW_NAME_PAD_X))
                    .text_size(px(text::META))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(gpui_base::input::Input::new(&field))
                    .into_any_element(),
                div()
                    .id("view-every-board")
                    .debug_selector(|| "view-every-board".into())
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(layout::STATUS_DOT_GAP))
                    .cursor_pointer()
                    .text_color(colour::TEXT_SECONDARY)
                    .on_mouse_down(gpui::MouseButton::Left, |_, window, cx| {
                        // The name field keeps the keyboard: its blur would save.
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .on_click(move |_, _, cx| switching.update(cx, |view, cx| view.toggle_every_board(cx)))
                    .child(crate::settings_view::switch(every_board))
                    .child("every board")
                    .into_any_element(),
            ]
        }
        (true, None) => {
            let (saving, clearing) = (board.clone(), board.clone());
            vec![
                link("crumb-save-view", "save as view\u{2026}")
                    .on_click(move |_, window, cx| saving.update(cx, |view, cx| view.start_saving(window, cx)))
                    .into_any_element(),
                link("crumb-clear", "clear")
                    .on_click(move |_, _, cx| clearing.update(cx, |view, cx| view.show_tag(None, cx)))
                    .into_any_element(),
            ]
        }
    };
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(layout::BREADCRUMB_GAP))
        .child(title.clone())
        .children(slot.is_some().then(|| div().flex_none().text_color(colour::QUIET).child("/")))
        .children(slot)
        .child(
            div()
                .debug_selector(move || count_selector)
                .flex_none()
                .text_color(colour::TEXT_SECONDARY)
                .child(SharedString::from(tasks)),
        )
        .children(after)
        .into_any_element()
}

fn timeline_crumb(workspace: &Entity<Workspace>, board: &str, cx: &mut gpui::App) -> gpui::AnyElement {
    let Some(timeline) = workspace.read(cx).timeline().cloned() else { return div().into_any_element() };
    let (column, range, count) = {
        let view = timeline.read(cx);
        (view.column(cx), view.range().label(), view.count())
    };
    let menu = timeline.update(cx, |view, cx| view.menu_element(cx));
    let button = timeline.read(cx).button.clone();
    let (going, open) = (workspace.clone(), board.to_string());
    let toggling = timeline.clone();
    let slash = || div().text_color(colour::QUIET).child("/");
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(layout::BREADCRUMB_GAP))
        .child(
            div()
                .id("crumb-board")
                .debug_selector({
                    let selector = format!("crumb-{board}");
                    move || selector
                })
                .cursor_pointer()
                .text_color(colour::TEXT_SECONDARY)
                .on_click(move |_, window, cx| going.update(cx, |w, cx| w.open_board(&open, window, cx)))
                .child(SharedString::from(board.to_string())),
        )
        .child(slash())
        .child(SharedString::from(column))
        .child(slash())
        .child(
            div()
                .relative()
                .child(
                    div()
                        .id("range-button")
                        .debug_selector(|| "range-button".into())
                        .cursor_pointer()
                        // In the title bar, which drags the window: a press here is the button's.
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .flex()
                        .gap(px(layout::STATUS_DOT_GAP))
                        .on_click(move |_, window, cx| toggling.update(cx, |view, cx| view.toggle_menu(window, cx)))
                        .child(SharedString::from(range))
                        .child(div().text_color(colour::TEXT_SECONDARY).child("\u{25be}"))
                        // Where it is, for the menu's press elsewhere.
                        .child(
                            gpui::canvas(move |bounds, _, _| button.set(Some(bounds)), |_, _, _, _| {})
                                .absolute()
                                .size_full(),
                        ),
                )
                .children(menu.map(|menu| {
                    gpui::deferred(
                        div().absolute().top(px(layout::TIMELINE_MENU_BELOW + text::BODY)).left(px(-10.0)).child(menu),
                    )
                    .with_priority(2)
                })),
        )
        .child(
            div()
                .debug_selector(|| "timeline-count".into())
                .text_color(colour::TEXT_SECONDARY)
                .child(SharedString::from(oyez_core::words::count(count, "task"))),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Run, TempDir};
    use gpui::{Bounds, Modifiers, Pixels, TestAppContext, VisualTestContext};
    use oyez_core::windows::{self, Location};
    use oyez_terminal::links::Opens;

    const FILES: &[(&str, &str)] = &[
        ("boards/alpha/one.md", "---\nstatus: todo\n---\n# One\n"),
        ("boards/beta/two.md", "---\nstatus: todo\n---\n# Two\n"),
        ("boards/beta/three.md", "---\nstatus: done\n---\n# Three\n"),
    ];

    fn open<'a>(cx: &'a mut TestAppContext, vault: &TempDir) -> &'a mut VisualTestContext {
        cx.executor().allow_parking();
        let root = vault.0.clone();
        let (_, cx) = cx.add_window_view(move |window, cx| board_window(&root, None, window, cx));
        redraw(cx);
        cx
    }

    /// The spike of docs/plans/offscreen-shots.md: a whole window, on a board as `oyez-board`
    /// draws it, drawn by Metal offscreen (no window shown, nothing on the screen) to a PNG in
    /// `target/app-shots/`, to set beside the mockup's. Ignored: it needs a Metal device, which a
    /// CI machine may lack; run by name with `-- --ignored`.
    #[test]
    #[ignore]
    fn a_window_draws_offscreen_to_a_png() {
        let drawn = offscreen_shot("board", |_, _| {});
        let (width, height) = crate::theme::layout::WINDOW_SIZE;
        assert_eq!(drawn, ((width * 2.) as u32, (height * 2.) as u32), "at 2x");
    }

    /// What's new drawn offscreen, at rest and under the pointer, to set beside `oyez-whats-new`
    /// (`target/app-shots/whats-new.png`, `whats-new-card.png`). Ignored, as the board's.
    #[test]
    #[ignore]
    fn whats_new_draws_offscreen_to_a_png() {
        offscreen_shot("whats-new", |_, cx| crate::whats_new::show(Some(whats_new()), cx));
        offscreen_shot("whats-new-card", |window, cx| {
            crate::whats_new::show(Some(whats_new()), cx);
            crate::whats_new::point_at(window, cx);
        });
    }

    /// A board window, as `oyez-board` draws it, drawn by Metal offscreen to
    /// `target/app-shots/<name>.png` once `prepare` ran with its window's id: the PNG's size.
    fn offscreen_shot(name: &str, prepare: impl FnOnce(gpui::WindowId, &mut App)) -> (u32, u32) {
        let text_system = std::sync::Arc::new(gpui_apple::AppleTextSystem::new());
        let mut cx = gpui::HeadlessAppContext::with_platform(
            text_system,
            std::sync::Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        cx.allow_parking();
        cx.update(|cx| {
            gpui_base::init(cx);
            cx.text_system().add_fonts(crate::assets::FONTS.map(std::borrow::Cow::Borrowed).to_vec()).unwrap();
        });
        let vault = TempDir::vault(&[
            ("boards/native-app/shortcuts.md", "---\nstatus: todo\n---\n# Keyboard shortcuts for moving tasks\n"),
            ("boards/native-app/empty-board.md", "---\nstatus: todo\n---\n# Empty state for a new board\n"),
            ("boards/native-app/drag-cards.md", "---\nstatus: ongoing\n---\n# Drag tasks between columns\n"),
            ("boards/native-app/pane-layout.md", "---\nstatus: review\n---\n# Persist pane layout per task\n"),
            ("boards/native-app/pty-resize.md", "---\nstatus: done\n---\n# Resize the PTY on pane split\n"),
            ("boards/website/hero.md", "---\nstatus: todo\n---\n# Hero\n"),
        ]);
        // A vault is a git repository, as the first run makes it.
        let init = std::process::Command::new("git").arg("-C").arg(&vault.0).args(["init", "-q"]).run();
        assert!(init.status.success());
        let root = vault.0.clone();
        let (width, height) = crate::theme::layout::WINDOW_SIZE;
        let window = cx
            .open_window(gpui::size(gpui::px(width), gpui::px(height)), move |window, cx| {
                cx.new(|cx| board_window(&root, None, window, cx))
            })
            .unwrap();
        cx.run_until_parked();
        let id = gpui::AnyWindowHandle::from(window).window_id();
        cx.update(|cx| prepare(id, cx));
        cx.run_until_parked();
        // Drawn again, with what `prepare` changed: a capture reads the last frame drawn.
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx)).unwrap();
        let image = cx.capture_screenshot(window.into()).unwrap();
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/app-shots");
        std::fs::create_dir_all(&out).unwrap();
        image.save(out.join(format!("{name}.png"))).unwrap();
        (image.width(), image.height())
    }

    fn redraw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Option<Bounds<Pixels>> {
        cx.debug_bounds(selector)
    }

    /// Whether `selector` is a notice at the window's bottom right, over what is there and above the
    /// status bar (`oyez-notice`), not in the bar.
    fn in_a_notice(cx: &mut VisualTestContext, selector: &'static str) -> bool {
        let (Some(notice), Some(bar)) = (bounds(cx, selector), bounds(cx, "status-bar")) else { return false };
        let width = cx.update(|window, _| window.bounds().size.width);
        let edge = px(crate::theme::layout::NOTICE_EDGE);
        notice.bottom() <= bar.top() - edge + px(0.5) && (notice.right() - (width - edge)).abs() < px(0.5)
    }

    /// The agents of the vault the window opened.
    fn vault_agents(cx: &mut VisualTestContext) -> Entity<crate::agents_model::AgentsModel> {
        cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all()[0].model.read(cx).agents().clone())
    }

    fn report(
        agents: &Entity<crate::agents_model::AgentsModel>,
        cx: &mut VisualTestContext,
        task: &str,
        pane: u64,
        report: oyez_core::agents::Report,
    ) {
        let task = TaskId::parse(task).unwrap();
        let pane = oyez_core::space::PaneId(pane);
        agents.update(cx, |agents, cx| {
            agents.opened(&task, pane);
            agents.report(&task, pane, report, std::time::SystemTime::now(), cx).unwrap();
        });
        redraw(cx);
    }

    #[gpui::test]
    fn command_delete_on_the_selected_task_sends_it_to_the_trash_and_a_refusal_offers_retry(cx: &mut TestAppContext) {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{Arc, Mutex};
        let vault = TempDir::vault(FILES);
        let trash = vault.0.join("../trash-of-the-test");
        std::fs::create_dir_all(&trash).unwrap();
        let (refuse, sent) = (Arc::new(AtomicBool::new(true)), Arc::new(Mutex::new(Vec::new())));
        let (refusing, record) = (refuse.clone(), sent.clone());
        let call: crate::trash::Call = Arc::new(move |path: &std::path::Path| {
            if refusing.load(Ordering::SeqCst) {
                return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
            }
            std::fs::rename(path, trash.join(path.file_name().unwrap()))?;
            record.lock().unwrap().push(path.to_path_buf());
            Ok(())
        });
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
            cx.set_global(crate::trash::Trash(call));
        });
        let cx = open(cx, &vault);
        cx.simulate_keystrokes("down cmd-backspace");
        let failed = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "delete-failed-try-again").is_some()
        });
        assert!(failed, "a refusal is said, with try again");
        assert!(in_a_notice(cx, "delete-failed") && bounds(cx, "row-one").is_some(), "in a notice; the row stays");
        refuse.store(false, Ordering::SeqCst);
        let retry = bounds(cx, "delete-failed-try-again").unwrap().center();
        cx.simulate_click(retry, gpui::Modifiers::default());
        let done = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "delete-done").is_some()
        });
        assert!(done, "said in grey once done");
        assert!(bounds(cx, "row-one").is_none(), "its row gone");
        assert_eq!(*sent.lock().unwrap(), [vault.0.join("boards/alpha/one.md")]);
    }

    #[gpui::test]
    fn a_click_on_a_delete_that_failed_opens_its_task_and_it_is_still_said(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let refused: crate::trash::Call =
            std::sync::Arc::new(|_: &std::path::Path| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied)));
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
            cx.set_global(crate::trash::Trash(refused));
        });
        let cx = open(cx, &vault);
        cx.simulate_keystrokes("down cmd-backspace");
        let failed = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "delete-failed").is_some()
        });
        assert!(failed, "on the board, a notice");
        let words = bounds(cx, "delete-failed-words").unwrap().center();
        cx.simulate_click(words, Modifiers::default());
        redraw(cx);
        let here = shown_workspace(cx).read_with(cx, |w, _| w.current().clone());
        assert_eq!(here, Location::Space(TaskId::parse("one").unwrap()), "its task, opened");
        assert!(bounds(cx, "delete-failed").is_some(), "still said, until its retry");
    }

    fn git(dir: &std::path::Path, args: &[&str]) {
        let out = std::process::Command::new("git").arg("-C").arg(dir).args(args).run();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    /// The vault in a repository with a remote, and a teammate's clone of it.
    fn shared(vault: &TempDir) -> (TempDir, TempDir) {
        let (remote, sam) = (TempDir::new(), TempDir::new());
        git(&remote.0, &["init", "-q", "--bare"]);
        for dir in [vault, &sam] {
            if dir.0 == vault.0 {
                git(&dir.0, &["init", "-q"]);
            } else {
                git(&dir.0, &["clone", "-q", remote.0.to_str().unwrap(), "."]);
            }
            let name = if dir.0 == vault.0 { "David" } else { "Sam" };
            for (key, value) in [("user.name", name), ("user.email", "x@example.com"), ("commit.gpgsign", "false")] {
                git(&dir.0, &["config", key, value]);
            }
            if dir.0 == vault.0 {
                git(&dir.0, &["add", "boards"]);
                git(&dir.0, &["commit", "-q", "-m", "first"]);
                git(&dir.0, &["remote", "add", "origin", remote.0.to_str().unwrap()]);
                git(&dir.0, &["push", "-q", "-u", "origin", "HEAD"]);
            }
        }
        git(&sam.0, &["pull", "-q"]);
        (remote, sam)
    }

    #[gpui::test]
    fn sync_now_runs_from_the_commands(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (_remote, sam) = shared(&vault);
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let cx = open(cx, &vault);
        // Its launch sync done, before the teammate pushes.
        for _ in 0..50 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            redraw(cx);
        }
        std::fs::write(sam.0.join("boards/alpha/new.md"), "---\nstatus: todo\n---\n# New\n").unwrap();
        git(&sam.0, &["add", "."]);
        git(&sam.0, &["commit", "-q", "-m", "new"]);
        git(&sam.0, &["push", "-q"]);
        cx.simulate_keystrokes("cmd-shift-p");
        cx.simulate_input("sync now");
        cx.simulate_keystrokes("enter");
        let pulled = crate::test_support::until(|| {
            redraw(cx);
            vault.0.join("boards/alpha/new.md").exists()
        });
        assert!(pulled, "synced at once");
    }

    #[gpui::test]
    fn a_task_a_pull_assigned_to_you_is_said_and_its_link_opens_it(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (_remote, sam) = shared(&vault);
        std::fs::write(sam.0.join("boards/alpha/one.md"), "---\nstatus: todo\nassignee: david\n---\n# One\n").unwrap();
        git(&sam.0, &["commit", "-q", "-am", "for david"]);
        git(&sam.0, &["push", "-q"]);
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let cx = open(cx, &vault);
        let said = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "sync-assigned").is_some()
        });
        assert!(said, "pulled at launch, the task assigned to you said");
        assert!(bounds(cx, "sync-said").is_some());
        let link = bounds(cx, "sync-assigned").unwrap().center();
        cx.simulate_click(link, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "crumb-title-one").is_some(), "its space open");
    }

    #[gpui::test]
    fn a_space_s_footer_offers_no_move_to_the_next_column(cx: &mut TestAppContext) {
        // David, 6 December 2026: the agent sets the status; a drag or the file, when you want to.
        let vault = TempDir::vault(&[("boards/alpha/old.md", "---\nstatus: review\n---\n# Old\n")]);
        let cx = open(cx, &vault);
        let workspace = shown_workspace(cx);
        let task = TaskId::parse("old").unwrap();
        workspace.update_in(cx, |w, window, cx| w.open_task(&task, window, cx));
        redraw(cx);
        assert!(bounds(cx, "move-on").is_none(), "no move to done");
    }

    #[gpui::test]
    fn the_status_bar_says_where_a_link_goes_while_command_is_held_over_it(cx: &mut TestAppContext) {
        // `oyez-link-address`.
        let vault = TempDir::vault(&[("boards/alpha/old.md", "---\nstatus: review\n---\n# Old\n")]);
        let cx = open(cx, &vault);
        let workspace = shown_workspace(cx);
        let task = TaskId::parse("old").unwrap();
        workspace.update_in(cx, |w, window, cx| w.open_task(&task, window, cx));
        redraw(cx);
        let bar = bounds(cx, "status-bar").unwrap();
        let window = cx.update(|window, _| window.window_handle().window_id());
        let view = cx.update(|_, cx| cx.new(|_| ()));
        let point = |url: String, cx: &mut VisualTestContext| {
            cx.update(|_, cx| crate::pointed::point(window, view.entity_id(), Some(Opens::Url(url)), cx));
            redraw(cx);
        };
        let long = format!("https://wiki.example.org/{}", "very-long-page-".repeat(40));
        cx.simulate_modifiers_change(Modifiers::command());
        point(long.clone(), cx);
        let said = bounds(cx, "link-said").expect("said while \u{2318} is held");
        assert!(said.right() <= bar.right(), "cut, never past the window: {said:?} in {bar:?}");
        assert_eq!(bounds(cx, "status-bar").unwrap().size.height, bar.size.height, "one line still");
        assert!(bounds(cx, "link-lock").is_none(), "https: no lock");
        point(long.replacen("https", "http", 1), cx);
        assert!(bounds(cx, "link-lock").is_some(), "http elsewhere: the open lock");
        point("http://localhost:3000/".into(), cx);
        assert!(bounds(cx, "link-lock").is_none(), "a dev server on this Mac");
        // ⌘ let go: whatever a view still says (one without the keyboard does not hear it), a
        // click would open nothing. The status bar hears it, and draws again on its own.
        cx.simulate_modifiers_change(Modifiers::default());
        cx.run_until_parked();
        assert!(bounds(cx, "link-said").is_none());
        cx.simulate_modifiers_change(Modifiers::command());
        cx.run_until_parked();
        assert!(bounds(cx, "link-said").is_some(), "and back with the key, the pointer still");
    }

    /// A vault whose `done` runs `exit 3`, trusted, with `old` and `other` in doing, open on its
    /// board: `old` moved to done, once its move has failed.
    fn failed_on_the_board(cx: &mut TestAppContext) -> (TempDir, &mut VisualTestContext) {
        let config = "columns: [doing, done]\nhooks:\n  on_status:\n    done: [\"exit 3\"]\n";
        let vault = TempDir::vault(&[
            ("boards/alpha/board.yml", config),
            ("boards/alpha/old.md", "---\nstatus: doing\n---\n# Old\n"),
            ("boards/alpha/other.md", "---\nstatus: doing\n---\n# Other\n"),
        ]);
        let trusted =
            oyez_core::hook_trust::Trusted { board: "alpha".into(), column: "done".into(), cmd: "exit 3".into() };
        oyez_core::hook_trust::trust(&vault.0, &trusted).unwrap();
        let cx = open(cx, &vault);
        let workspace = shown_workspace(cx);
        let model = workspace.read_with(cx, |w, _| w.model().clone());
        model.update(cx, |model, cx| model.move_task(&TaskId::parse("old").unwrap(), "done", cx));
        let stopped = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "move-stopped-old").is_some()
        });
        assert!(stopped, "not moved to done: exit 3 failed");
        (vault, cx)
    }

    #[gpui::test]
    fn a_failure_is_said_wherever_you_are_but_over_its_own_pane(cx: &mut TestAppContext) {
        let (_vault, cx) = failed_on_the_board(cx);
        assert!(in_a_notice(cx, "move-stopped-old"), "on the board, a notice");
        let workspace = shown_workspace(cx);
        let (old, other) = (TaskId::parse("old").unwrap(), TaskId::parse("other").unwrap());
        workspace.update_in(cx, |w, window, cx| w.open_task(&other, window, cx));
        redraw(cx);
        assert!(in_a_notice(cx, "move-stopped-old"), "in another task's space");
        workspace.update_in(cx, |w, window, cx| w.open_task(&old, window, cx));
        let space = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.space(&old).cloned());
        let shown = crate::test_support::until(|| {
            redraw(cx);
            space(cx).is_some_and(|space| space.read_with(cx, |space, _| space.hooks().is_some()))
        });
        assert!(shown, "its space, its run's pane in it");
        redraw(cx);
        assert!(bounds(cx, "move-stopped-old").is_none(), "its pane on screen says it: no notice over it");
        let space = space(cx).unwrap();
        let tab = space.read_with(cx, |space, _| space.hooks().map(|(tab, _)| tab)).unwrap();
        let closed = space.update_in(cx, |space, window, cx| space.close_pane_for(None, tab, window, cx));
        assert!(closed.is_ok(), "{closed:?}");
        redraw(cx);
        assert!(in_a_notice(cx, "move-stopped-old"), "its pane closed: said here too");
    }

    #[gpui::test]
    fn a_notice_over_a_pane_with_a_foot_comes_up_above_it(cx: &mut TestAppContext) {
        let config =
            "columns: [doing, review, done]\nhooks:\n  on_status:\n    review: [\"true\"]\n    done: [\"exit 3\"]\n";
        let vault = TempDir::vault(&[
            ("boards/alpha/board.yml", config),
            ("boards/alpha/old.md", "---\nstatus: doing\n---\n# Old\n"),
            ("boards/alpha/other.md", "---\nstatus: doing\n---\n# Other\n"),
        ]);
        for (column, cmd) in [("review", "true"), ("done", "exit 3")] {
            let trusted =
                oyez_core::hook_trust::Trusted { board: "alpha".into(), column: column.into(), cmd: cmd.into() };
            oyez_core::hook_trust::trust(&vault.0, &trusted).unwrap();
        }
        let cx = open(cx, &vault);
        let workspace = shown_workspace(cx);
        let (old, other) = (TaskId::parse("old").unwrap(), TaskId::parse("other").unwrap());
        workspace.update_in(cx, |w, window, cx| w.open_task(&other, window, cx));
        let model = workspace.read_with(cx, |w, _| w.model().clone());
        model.update(cx, |model, cx| model.move_task(&other, "review", cx));
        let footed = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "hooks-foot").is_some() && !workspace.read_with(cx, |w, _| w.is_moving(&other))
        });
        assert!(footed, "other's review hooks ran, in a pane with a foot at the bottom right");
        model.update(cx, |model, cx| model.move_task(&old, "done", cx));
        let said = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "move-stopped-old").is_some()
        });
        assert!(said, "old's failure, said in other's space");
        let (notice, foot) = (bounds(cx, "move-stopped-old").unwrap(), bounds(cx, "hooks-foot").unwrap());
        let edge = px(crate::theme::layout::NOTICE_EDGE);
        assert!(notice.bottom() <= foot.top() - edge + px(0.5), "above the pane's foot: {notice:?} {foot:?}");
    }

    #[gpui::test]
    fn a_failure_with_no_agent_offers_try_again_and_move_anyway_and_a_click_shows_its_pane(cx: &mut TestAppContext) {
        let (_vault, cx) = failed_on_the_board(cx);
        let workspace = shown_workspace(cx);
        let old = TaskId::parse("old").unwrap();
        let said = cx.update(|_, cx| {
            let (fix, stage) = workspace.read(cx).fixing(&old, cx).unwrap();
            oyez_core::fixing::said(&fix, &stage)
        });
        assert_eq!(said.words, "Not moved to done: exit 3 failed");
        assert_eq!(said.sub.as_deref(), Some("old"), "no tool said what failed: the task alone");
        let (again, anyway) = (bounds(cx, "move-stopped-old-try-again"), bounds(cx, "move-stopped-old-move-anyway"));
        assert!(again.is_some() && anyway.is_some(), "try again, move anyway");
        assert!(bounds(cx, "move-stopped-old-show-output").is_none(), "a click on it shows it: no Show output");
        let words = bounds(cx, "move-stopped-old-words").unwrap().center();
        cx.simulate_click(words, Modifiers::default());
        let on_its_pane = crate::test_support::until(|| {
            redraw(cx);
            let Some(space) = workspace.read_with(cx, |w, _| w.space(&old).cloned()) else { return false };
            space.read_with(cx, |space, _| space.hooks().is_some_and(|(tab, _)| tab == space.focused_tab()))
        });
        assert!(on_its_pane, "a click on it: its space, the failure's pane focused");
        assert!(bounds(cx, "move-stopped-old").is_none(), "there, the pane says it");
    }

    #[gpui::test]
    fn a_failure_with_its_agent_offers_only_to_send_it_there_from_anywhere(cx: &mut TestAppContext) {
        use oyez_core::fixing::Stage;
        let config = "columns: [doing, done]\nhooks:\n  on_status:\n    done: [\"exit 3\"]\n";
        let vault = TempDir::vault(&[
            ("boards/alpha/board.yml", config),
            ("boards/alpha/old.md", "---\nstatus: doing\n---\n# Old\n"),
        ]);
        let trusted =
            oyez_core::hook_trust::Trusted { board: "alpha".into(), column: "done".into(), cmd: "exit 3".into() };
        oyez_core::hook_trust::trust(&vault.0, &trusted).unwrap();
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let cx = open(cx, &vault);
        let workspace = shown_workspace(cx);
        let old = TaskId::parse("old").unwrap();
        workspace.update_in(cx, |w, window, cx| w.open_task(&old, window, cx));
        let started = crate::test_support::until(|| {
            redraw(cx);
            workspace.read_with(cx, |w, _| w.space(&old).is_some())
        });
        assert!(started);
        report(&vault_agents(cx), cx, "old", 0, oyez_core::agents::Report::Working);
        let model = workspace.read_with(cx, |w, _| w.model().clone());
        model.update(cx, |model, cx| model.move_task(&old, "done", cx));
        let agent = crate::test_support::until(|| {
            redraw(cx);
            workspace.read_with(cx, |w, cx| w.failure_agent(&old, cx).is_some())
        });
        assert!(agent, "its agent, to send it to");
        workspace.update_in(cx, |w, window, cx| w.open_board("alpha", window, cx));
        redraw(cx);
        assert!(in_a_notice(cx, "move-stopped-old"), "on the board");
        assert!(bounds(cx, "move-stopped-old-send").is_some(), "Send to its agent");
        for gone in ["move-stopped-old-try-again", "move-stopped-old-move-anyway"] {
            assert!(bounds(cx, gone).is_none(), "{gone}: the agent alone");
        }
        cx.simulate_keystrokes("cmd-shift-l");
        let sent = crate::test_support::until(|| {
            redraw(cx);
            workspace.read_with(cx, |w, cx| w.fixing(&old, cx).map(|(_, stage)| stage)) == Some(Stage::OnIt)
        });
        assert!(sent, "\u{21e7}\u{2318}L from the board: its agent is on it");
        assert!(bounds(cx, "move-stopped-old").is_some() && bounds(cx, "move-stopped-old-send").is_none());
    }

    #[gpui::test]
    fn a_failure_s_notice_closed_is_closed_for_all_it_would_say_after(cx: &mut TestAppContext) {
        let (_vault, cx) = failed_on_the_board(cx);
        let workspace = shown_workspace(cx);
        let old = TaskId::parse("old").unwrap();
        let close = bounds(cx, "move-stopped-old-close").unwrap().center();
        cx.simulate_click(close, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "move-stopped-old").is_none(), "closed");
        // Moved again: what it would say of the retry is not said either.
        workspace.update_in(cx, |w, window, cx| w.retry_move(&old, window, cx));
        let again = crate::test_support::until(|| {
            redraw(cx);
            workspace.read_with(cx, |w, cx| w.fixing(&old, cx).is_some_and(|(fix, _)| fix.failures == 2))
        });
        assert!(again, "it failed again");
        assert!(bounds(cx, "move-stopped-old").is_some(), "a new failure: said again");
    }

    #[gpui::test]
    fn tasks_in_review_add_nothing_to_the_status_bar(cx: &mut TestAppContext) {
        // David, 5 December 2026: the status bar says agents, not columns.
        let vault = TempDir::vault(&[("boards/alpha/old.md", "---\nstatus: review\n---\n# Old\n")]);
        let cx = open(cx, &vault);
        assert!(bounds(cx, "to-review").is_none());
    }

    #[gpui::test]
    fn agents_light_the_sidebar_and_the_status_bar_says_them(cx: &mut TestAppContext) {
        use oyez_core::agents::Report;
        let vault = TempDir::vault(FILES);
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let cx = open(cx, &vault);
        let agents = vault_agents(cx);
        assert!(
            bounds(cx, "agents-working").is_none() && bounds(cx, "agents-waiting").is_none(),
            "none yet: nothing said"
        );
        report(&agents, cx, "two", 0, Report::Working);
        report(&agents, cx, "three", 0, Report::NeedsYou);
        assert!(bounds(cx, "sidebar-dot-beta-0").is_some() && bounds(cx, "sidebar-dot-beta-1").is_some());
        assert!(bounds(cx, "sidebar-dot-alpha-0").is_none(), "alpha has no agent");
        let said = cx.update(|_, cx| crate::window::agents_said(&agents, cx));
        assert_eq!(said, (Some("1 agent working".into()), Some("1 waiting on you".into())));
        let waiting = bounds(cx, "agents-waiting").expect("the blue half");
        cx.simulate_click(waiting.center(), Modifiers::default());
        assert!(wait_for(cx, "task-file"), "it opens the task waiting on you, the only one");
    }

    /// The milestone's own test: an agent reports as `oyez status` does, over the real socket, and
    /// one frame later every surface says so.
    #[gpui::test]
    fn a_fake_agent_s_report_flips_every_surface_within_one_frame(cx: &mut TestAppContext) {
        use oyez_core::agents::Report;
        use oyez_core::protocol::{Reply, Request};
        let vault = TempDir::vault(FILES);
        windows::save(&vault.0, &[Location::Board("beta".into())]).unwrap();
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let dir = crate::test_support::SocketDir::new();
        let socket = crate::socket_server::AppSocket::start(&dir.socket()).unwrap();
        cx.update(|cx| crate::agents_model::serve(&socket, cx));
        let cx = open(cx, &vault);
        let agents = vault_agents(cx);
        let row = bounds(cx, "row-two").expect("a task");
        cx.simulate_click(row.center(), Modifiers::default());
        assert!(wait_for(cx, "task-file"), "its space");
        assert!(bounds(cx, "pane-agent").is_none() && bounds(cx, "agents-working").is_none());

        // The agent's hook, in pane 0 of `two`.
        let path = dir.socket();
        let hook = std::thread::spawn(move || {
            let request = Request::Status {
                task: TaskId::parse("two").unwrap(),
                pane: oyez_core::space::PaneId(0),
                report: Report::Working,
                detail: Default::default(),
            };
            oyez_core::socket::call(&path, &request.into(), crate::test_support::HANG)
        });
        while !hook.is_finished() {
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(hook.join().unwrap().unwrap(), Ok(Reply::Noted));
        // One frame.
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(bounds(cx, "pane-agent").is_some(), "the pane's header");
        assert!(bounds(cx, "sidebar-dot-beta-0").is_some(), "the sidebar");
        assert_eq!(cx.update(|_, cx| agents_said(&agents, cx)).0.as_deref(), Some("1 agent working"), "the status bar");
        assert!(bounds(cx, "agents-working").is_some());
        // The task's row, back on the board.
        cx.simulate_keystrokes("cmd-[");
        redraw(cx);
        assert!(bounds(cx, "row-dot-two-working").is_some(), "the task's row");
    }

    /// Opens Add vault from the switcher's menu: its sheet.
    fn add_vault_sheet(cx: &mut VisualTestContext) -> Entity<crate::add_vault::AddVaultSheet> {
        let switcher = bounds(cx, "vault-switcher").expect("the switcher").center();
        cx.simulate_click(switcher, Modifiers::default());
        redraw(cx);
        let add = bounds(cx, "vault-clone").expect("Clone a vault in its menu").center();
        cx.simulate_click(add, Modifiers::default());
        redraw(cx);
        let workspace =
            cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().shown().unwrap().workspace.clone().unwrap().1);
        workspace.read_with(cx, |w, _| w.add_vault_sheet().cloned()).expect("its sheet")
    }

    #[gpui::test]
    fn a_folder_opened_is_a_vault_an_empty_one_made_one_named_after_it(cx: &mut TestAppContext) {
        use oyez_core::settings::KnownVault;
        let personal = TempDir::vault(FILES);
        let (elsewhere, settings) = (TempDir::new(), TempDir::new().0.join("settings.json"));
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
            let known = vec![KnownVault { name: "personal".into(), path: personal.0.clone() }];
            crate::vaults::know(known, Some(settings.clone()), cx);
        });
        let cx = open(cx, &personal);
        // A folder with other files is not made a vault: said, nothing added.
        let busy = elsewhere.0.join("code");
        std::fs::create_dir_all(&busy).unwrap();
        std::fs::write(busy.join("main.rs"), "fn main() {}\n").unwrap();
        cx.update(|window, cx| crate::vaults::open_folder(busy.clone(), window, cx));
        let said = crate::test_support::until(|| {
            redraw(cx);
            cx.update(|_, cx| {
                crate::vaults::trouble(cx).is_some_and(|(said, _)| said.words.contains("holds other files"))
            })
        });
        assert!(said, "why it is not one");
        assert!(!busy.join("boards").exists());
        // The panel's New Folder: empty, made a vault.
        let folder = elsewhere.0.join("open-source");
        std::fs::create_dir_all(&folder).unwrap();
        cx.update(|window, cx| crate::vaults::open_folder(folder.clone(), window, cx));
        let switched = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, &*Box::leak(format!("crumb-{}", crate::first_run::FIRST_BOARD).into_boxed_str())).is_some()
        });
        assert!(switched, "made, and shown");
        assert!(oyez_core::vault::is_vault(&folder));
        let remembered = oyez_core::settings::load(&settings).unwrap();
        let last = remembered.vaults.last().map(|v| (v.name.as_str(), v.path.clone()));
        assert_eq!(last, Some(("open-source", folder.clone())), "named after its folder: renamed in its row");
        assert_eq!(remembered.current(), Some(folder.as_path()), "and current");
        assert_eq!(cx.update(|_, cx| crate::vaults::known(cx).len()), 2, "in the switcher");
    }

    /// Two vaults this Mac knows, `personal` shown and `work` open behind, and where they are
    /// remembered.
    /// The window's workspace, of the vault it shows.
    fn shown_workspace(cx: &mut VisualTestContext) -> Entity<crate::workspace::Workspace> {
        cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().shown().unwrap().workspace.clone().unwrap().1)
    }

    /// An agent says it waits on you, in its own words.
    fn waits(agents: &Entity<crate::agents_model::AgentsModel>, cx: &mut VisualTestContext, task: &str, said: &str) {
        let task = TaskId::parse(task).unwrap();
        let pane = oyez_core::space::PaneId(1);
        let detail = oyez_core::agents::Detail {
            harness: Some("claude".into()),
            message: Some(said.into()),
            ..Default::default()
        };
        agents.update(cx, |agents, cx| {
            agents.opened(&task, pane);
            let waiting = oyez_core::agents::Report::NeedsYou;
            agents.report_with(&task, pane, waiting, detail, std::time::SystemTime::now(), cx).unwrap();
        });
        redraw(cx);
    }

    #[gpui::test]
    fn an_agent_waiting_on_you_is_a_banner_and_the_badge_and_its_click_opens_where_it_waits(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_app_identity("local.oyez.dev", "oyez"));
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        cx.update(|window, _| window.activate_window());
        redraw(cx);
        let agents = vault_agents(cx);
        waits(&agents, cx, "one", "Claude needs your permission to use Bash");
        let shown = cx.shown_system_notifications();
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert_eq!((shown[0].tag.as_ref(), shown[0].title.as_ref()), ("one", "Claude Code needs permission"));
        assert_eq!(shown[0].body.as_ref(), "alpha \u{b7} one\nClaude needs your permission to use Bash");
        assert_eq!(shown[0].actions.iter().map(|action| action.label.as_ref()).collect::<Vec<_>>(), ["Open task"]);
        assert_eq!(cx.update(|_, cx| crate::notifications::badge(cx)), 1, "the status bar's blue count");
        cx.simulate_system_notification_response(gpui::SystemNotificationResponse {
            tag: "one".into(),
            action_id: Some("open-task".into()),
        });
        redraw(cx);
        let here = shown_workspace(cx).read_with(cx, |w, _| w.current().clone());
        assert_eq!(here, oyez_core::windows::Location::Space(TaskId::parse("one").unwrap()), "where it waits");
        assert!(
            crate::test_support::until(|| {
                redraw(cx);
                cx.dismissed_system_notifications().iter().any(|tag| tag == "one")
            }),
            "looked at: taken down"
        );
        assert_eq!(cx.shown_system_notifications().len(), 1, "and not told again");
    }

    #[gpui::test]
    fn a_banner_s_changes_within_ten_seconds_post_once_the_latest_words(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_app_identity("local.oyez.dev", "oyez"));
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        let agents = vault_agents(cx);
        waits(&agents, cx, "one", "Which one?");
        cx.executor().advance_clock(std::time::Duration::from_secs(3));
        waits(&agents, cx, "one", "Which one, the red or the blue?");
        let bodies = |cx: &mut VisualTestContext| {
            cx.shown_system_notifications().iter().map(|shown| shown.body.to_string()).collect::<Vec<_>>()
        };
        assert_eq!(bodies(cx).len(), 1, "held: {:?}", bodies(cx));
        cx.executor().advance_clock(std::time::Duration::from_secs(7));
        redraw(cx);
        assert_eq!(bodies(cx).last().map(String::as_str), Some("alpha \u{b7} one\nWhich one, the red or the blue?"));
        assert_eq!(bodies(cx).len(), 2, "once, 10 s after the first");
    }

    #[gpui::test]
    fn a_board_s_file_says_where_it_is_in_the_breadcrumb(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        let workspace = shown_workspace(cx);
        let board = workspace.read_with(cx, |w, _| w.board().clone());
        board.update(cx, |_, cx| cx.emit(crate::board::EditBoardFile("alpha".into())));
        let shown = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "crumb-board-file").is_some()
        });
        assert!(shown, "alpha / board.yml");
        assert!(bounds(cx, "crumb-alpha").is_some(), "its board, a way back");
    }

    #[gpui::test]
    fn a_space_s_title_bar_says_its_task_s_column_and_follows_it(cx: &mut TestAppContext) {
        // David, 30 December 2026 (`oyez-space-status`): `board / title · column`.
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        let workspace = shown_workspace(cx);
        workspace.update_in(cx, |w, window, cx| w.open_task(&TaskId::parse("one").unwrap(), window, cx));
        redraw(cx);
        let title = bounds(cx, "crumb-title-one").expect("the task's title");
        let column = bounds(cx, "crumb-column-todo").expect("its column");
        assert!(column.left() > title.right(), "after its title");
        assert!((column.center().y - title.center().y).abs() < px(1.), "on its line");

        crate::test_support::write(vault.0.join("boards/alpha/one.md"), "---\nstatus: done\n---\n# One\n");
        let moved = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "crumb-column-done").is_some()
        });
        assert!(moved, "moved by its file: its new column, at once");
        assert!(bounds(cx, "crumb-column-todo").is_none());
    }

    #[gpui::test]
    fn a_task_whose_status_names_no_column_says_no_status(cx: &mut TestAppContext) {
        let vault = TempDir::vault(&[
            ("boards/alpha/bare.md", "---\ntitle: Bare\n---\n"),
            ("boards/alpha/lost.md", "---\nstatus: lost\n---\n# Lost\n"),
        ]);
        let cx = open(cx, &vault);
        let workspace = shown_workspace(cx);
        for task in ["bare", "lost"] {
            workspace.update_in(cx, |w, window, cx| w.open_task(&TaskId::parse(task).unwrap(), window, cx));
            redraw(cx);
            assert!(bounds(cx, "crumb-column-no status").is_some(), "{task}: where the board shows it");
        }
    }

    #[gpui::test]
    fn a_narrow_window_cuts_a_task_s_title_never_its_column(cx: &mut TestAppContext) {
        let long = "Persist pane layout per task across restarts and vault switches, and more";
        let file = format!("---\nstatus: review\n---\n# {long}\n");
        let vault = TempDir::vault(&[("boards/alpha/long.md", file.as_str())]);
        let cx = open(cx, &vault);
        cx.simulate_resize(gpui::size(px(735.), px(600.)));
        let workspace = shown_workspace(cx);
        workspace.update_in(cx, |w, window, cx| w.open_task(&TaskId::parse("long").unwrap(), window, cx));
        redraw(cx);
        let column = bounds(cx, "crumb-column-review").expect("its column");
        let title = bounds(cx, "crumb-title-long").expect("its title");
        assert!(column.right() <= px(735.), "in the window: {column:?}");
        assert!(title.right() < column.left(), "the title cut before it");
        assert!(title.size.height < px(text::META * text::LINE_HEIGHT * 1.5), "on one line, cut: {title:?}");
        assert!(column.size.width >= px(text::META * 0.55 * 6.), "review, whole: {column:?}");
    }

    #[gpui::test]
    fn the_vault_s_repos_yml_says_its_name_alone_in_the_breadcrumb(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        cx.dispatch_action(crate::workspace::EditReposFile);
        let shown = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "crumb-repos-file").is_some()
        });
        assert!(shown, "repos.yml");
        assert!(bounds(cx, "crumb-alpha").is_none(), "the vault's, not the board's");
    }

    #[gpui::test]
    fn a_task_s_title_is_renamed_where_the_title_bar_says_it(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        cx.update(gpui_base::init);
        let cx = open(cx, &vault);
        let workspace = shown_workspace(cx);
        let one = TaskId::parse("one").unwrap();
        workspace.update_in(cx, |w, window, cx| w.open_task(&one, window, cx));
        redraw(cx);
        let click_title = |cx: &mut VisualTestContext| {
            let title = bounds(cx, "crumb-title-one").expect("the task's title");
            cx.simulate_click(title.center(), Modifiers::default());
            redraw(cx);
        };
        let file = vault.0.join("boards/alpha/one.md");
        let on_disk = || std::fs::read_to_string(&file).unwrap();

        let focused = |cx: &mut VisualTestContext| cx.update(|window, cx| window.focused(cx));
        let pane = focused(cx);
        assert!(pane.is_some(), "its pane has the keyboard");
        click_title(cx);
        assert!(bounds(cx, "crumb-title-field").is_some(), "a click: its title a field, in place");
        assert_ne!(focused(cx), pane, "the field has the keyboard");
        cx.simulate_input("Two");
        cx.simulate_keystrokes("escape");
        redraw(cx);
        assert!(bounds(cx, "crumb-title-field").is_none(), "escape leaves it");
        assert_eq!(on_disk(), FILES[0].1);
        assert_eq!(focused(cx), pane, "the keyboard back in its pane");

        click_title(cx);
        cx.simulate_input("One, renamed");
        cx.simulate_keystrokes("enter");
        redraw(cx);
        assert!(bounds(cx, "crumb-title-field").is_none());
        assert_eq!(focused(cx), pane);
        let shown = |cx: &mut VisualTestContext| {
            let vault = workspace.read_with(cx, |w, cx| w.model().read(cx).vault().clone());
            vault.find(&one).ok().and_then(|(_, task)| task.title.clone())
        };
        assert_eq!(shown(cx).as_deref(), Some("One, renamed"), "said at once");
        let written = crate::test_support::until(|| {
            redraw(cx);
            on_disk() == "---\nstatus: todo\n---\n# One, renamed\n"
        });
        assert!(written, "{}", on_disk());
    }

    #[gpui::test]
    fn a_board_is_renamed_where_the_title_bar_says_it(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        cx.update(gpui_base::init);
        let cx = open(cx, &vault);
        let workspace = shown_workspace(cx);
        workspace.update_in(cx, |w, window, cx| w.open_board("alpha", window, cx));
        redraw(cx);
        let click_name = |cx: &mut VisualTestContext| {
            let name = bounds(cx, "crumb-alpha").expect("the board's name");
            cx.simulate_click(name.center(), Modifiers::default());
            redraw(cx);
        };
        click_name(cx);
        let field = bounds(cx, "crumb-title-field").expect("a click: its name a field, in place");
        assert!(field.size.width > px(0.), "a field you can see, to type in: {field:?}");
        cx.simulate_input("nope");
        cx.simulate_keystrokes("escape");
        redraw(cx);
        assert!(bounds(cx, "crumb-title-field").is_none() && vault.0.join("boards/alpha").is_dir(), "escape leaves it");
        click_name(cx);
        cx.simulate_input("Engine Room");
        cx.simulate_keystrokes("enter");
        let renamed = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "crumb-engine-room").is_some()
        });
        assert!(renamed, "read kindly as a name: engine-room");
        assert!(vault.0.join("boards/engine-room").is_dir() && !vault.0.join("boards/alpha").exists());
    }

    #[gpui::test]
    fn a_board_s_menu_opens_on_a_right_click_and_renames_where_the_title_bar_says_it(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        cx.update(gpui_base::init);
        let cx = open(cx, &vault);
        let workspace = shown_workspace(cx);
        let one = TaskId::parse("one").unwrap();
        workspace.update_in(cx, |w, window, cx| w.open_task(&one, window, cx));
        redraw(cx);
        let row = bounds(cx, "sidebar-alpha").expect("its row");
        cx.simulate_mouse_down(row.center(), gpui::MouseButton::Right, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "board-menu").is_some(), "its menu, at the pointer");
        for item in ["board-rename", "board-show", "board-delete"] {
            assert!(bounds(cx, item).is_some(), "{item}");
        }
        let rename = bounds(cx, "board-rename").unwrap();
        cx.simulate_click(rename.center(), Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "board-menu").is_none(), "chosen: closed");
        let here = workspace.read_with(cx, |w, _| w.current().clone());
        assert_eq!(here, Location::Board("alpha".into()), "on its board");
        assert!(bounds(cx, "crumb-title-field").is_some(), "its name a field, in the title bar");
        cx.simulate_keystrokes("escape");
        redraw(cx);
        // Its name in the title bar, right-clicked: the same menu.
        let name = bounds(cx, "crumb-alpha").expect("its name");
        cx.simulate_mouse_down(name.center(), gpui::MouseButton::Right, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "board-menu").is_some());
    }

    #[gpui::test]
    fn the_banners_refused_while_macos_asked_are_posted_again_once_allowed(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_app_identity("local.oyez.dev", "oyez"));
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        let agents = vault_agents(cx);
        waits(&agents, cx, "one", "Which one?");
        assert_eq!(cx.shown_system_notifications().len(), 1);
        cx.update(|_, cx| crate::notifications::allowed(cx));
        let shown = cx.shown_system_notifications();
        assert_eq!(shown.iter().map(|shown| shown.tag.as_ref()).collect::<Vec<_>>(), ["one", "one"], "posted again");
    }

    #[gpui::test]
    fn a_vault_not_shown_posts_nothing(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_app_identity("local.oyez.dev", "oyez"));
        let (_personal, _work, _settings, cx) = two_vaults(cx);
        let work = cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all()[1].model.read(cx).agents().clone());
        waits(&work, cx, "x", "Which one?");
        assert!(cx.shown_system_notifications().is_empty(), "banners come from the vault shown only");
        cx.simulate_keystrokes("ctrl-cmd-2");
        redraw(cx);
        let shown = cx.shown_system_notifications();
        assert_eq!(
            shown.iter().map(|shown| shown.title.as_ref()).collect::<Vec<_>>(),
            ["Claude Code has a question"],
            "shown: it tells"
        );
    }

    fn two_vaults(cx: &mut TestAppContext) -> (TempDir, TempDir, PathBuf, &mut VisualTestContext) {
        use oyez_core::settings::KnownVault;
        let personal = TempDir::vault(FILES);
        let work = TempDir::vault(&[("boards/team/x.md", "---\nstatus: todo\n---\n# X\n")]);
        let settings = TempDir::new().0.join("settings.json");
        for vault in [&personal, &work] {
            oyez_core::settings::remember(&settings, &vault.0, None).unwrap();
        }
        oyez_core::settings::remember(&settings, &personal.0, None).unwrap();
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
            let known = [("personal", &personal), ("work", &work)]
                .map(|(name, vault)| KnownVault { name: name.into(), path: vault.0.clone() });
            crate::vaults::know(known.to_vec(), Some(settings.clone()), cx);
        });
        let cx = open(cx, &personal);
        cx.update(|_, cx| crate::vaults::open_others(cx));
        assert!(crate::test_support::until(|| {
            redraw(cx);
            cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all().len()) == 2
        }));
        (personal, work, settings, cx)
    }

    #[gpui::test]
    fn go_to_lists_the_other_vaults_and_switches_to_one(cx: &mut TestAppContext) {
        let (_personal, _work, _settings, cx) = two_vaults(cx);
        cx.simulate_keystrokes("cmd-p");
        redraw(cx);
        cx.simulate_input("work");
        redraw(cx);
        cx.simulate_keystrokes("enter");
        let switched = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "crumb-team").is_some()
        });
        assert!(switched, "the other vault, chosen in Go to, shown");
    }

    /// Right-clicks a vault's row in the switcher's menu: its own menu.
    fn vault_menu(cx: &mut VisualTestContext, row: usize) {
        if bounds(cx, "vault-menu").is_none() {
            let switcher = bounds(cx, "vault-switcher").unwrap().center();
            cx.simulate_click(switcher, Modifiers::default());
            redraw(cx);
        }
        let selector: &'static str = Box::leak(format!("vault-row-{row}").into_boxed_str());
        let at = bounds(cx, selector).expect("its row").center();
        cx.simulate_mouse_down(at, gpui::MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(at, gpui::MouseButton::Right, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "vault-row-menu").is_some(), "its own menu");
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let at = bounds(cx, selector).unwrap_or_else(|| panic!("{selector} is not drawn")).center();
        cx.simulate_click(at, Modifiers::default());
        redraw(cx);
    }

    #[gpui::test]
    fn removing_a_vault_forgets_it_and_leaves_its_folder(cx: &mut TestAppContext) {
        let (_personal, work, settings, cx) = two_vaults(cx);
        vault_menu(cx, 1);
        click(cx, "vault-remove");
        assert!(bounds(cx, "remove-vault").is_some(), "it asks first");
        assert!(bounds(cx, "remove-vault-unpushed").is_none(), "no remote: nothing said of pushing");
        cx.simulate_keystrokes("cmd-backspace");
        redraw(cx);
        assert!(bounds(cx, "remove-vault").is_none());
        assert_eq!(cx.update(|_, cx| crate::vaults::known(cx).len()), 1, "forgotten here");
        assert_eq!(cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all().len()), 1, "and let go");
        assert!(oyez_core::vault::is_vault(&work.0), "its folder stays");
        assert!(
            crate::test_support::until(|| {
                redraw(cx);
                oyez_core::settings::load(&settings).unwrap().vaults.len() == 1
            }),
            "and on this Mac"
        );
        vault_menu(cx, 0);
        click(cx, "vault-remove");
        assert!(bounds(cx, "remove-vault").is_none(), "the last vault stays");
        // Its own menu, out past the switcher's now that it has one row, still takes clicks.
        click(cx, "vault-rename");
        assert!(bounds(cx, "vault-rename-field").is_some(), "its items work wherever the menu falls");
    }

    /// Opens the switcher's menu, presses on vault row `from` and drags it into the top quarter of
    /// row `to`; lets go there, unless `escape` first.
    fn drag_vault(cx: &mut VisualTestContext, from: usize, to: usize, escape: bool) {
        use gpui::MouseButton;
        if bounds(cx, "vault-menu").is_none() {
            click(cx, "vault-switcher");
        }
        let row = |cx: &mut VisualTestContext, at: usize| {
            let selector: &'static str = Box::leak(format!("vault-row-{at}").into_boxed_str());
            bounds(cx, selector).expect("its row")
        };
        let start = row(cx, from).center();
        let over = row(cx, to);
        let end = gpui::point(over.center().x, over.top() + over.size.height / 4.0);
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        for step in 1..=4 {
            cx.simulate_mouse_move(
                start + (end - start) * (step as f32 / 4.0),
                MouseButton::Left,
                Modifiers::default(),
            );
            redraw(cx);
        }
        assert!(cx.update(|_, cx| cx.has_active_drag()), "dragging");
        assert!(bounds(cx, "vault-veil").is_some(), "its row veiled where it was");
        assert!(bounds(cx, "vault-landing").is_some(), "the blue hairline where it lands");
        if escape {
            cx.simulate_keystrokes("escape");
            redraw(cx);
            assert!(!cx.update(|_, cx| cx.has_active_drag()), "Escape let go of it");
        }
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        redraw(cx);
    }

    fn vault_names(cx: &mut VisualTestContext) -> Vec<String> {
        cx.update(|_, cx| crate::vaults::known(cx).iter().map(|vault| vault.name.clone()).collect())
    }

    #[gpui::test]
    fn a_vault_dragged_above_another_takes_its_place_and_its_key(cx: &mut TestAppContext) {
        let (_personal, work, settings, cx) = two_vaults(cx);
        drag_vault(cx, 1, 0, false);
        assert_eq!(vault_names(cx), ["work", "personal"]);
        assert!(bounds(cx, "vault-menu").is_some(), "the menu stays open");
        assert!(bounds(cx, "vault-veil").is_none() && bounds(cx, "vault-landing").is_none(), "the drag is over");
        // `personal` is shown: its check moves down with it, `work` is ⌃⌘1 now.
        assert!(bounds(cx, "vault-key-0").is_some() && bounds(cx, "vault-check-1").is_some());
        let written = crate::test_support::until(|| {
            redraw(cx);
            oyez_core::settings::load(&settings).unwrap().vaults.first().map(|v| v.path.clone()) == Some(work.0.clone())
        });
        assert!(written, "this Mac's order");
        cx.simulate_keystrokes("escape");
        cx.simulate_keystrokes("ctrl-cmd-1");
        redraw(cx);
        assert!(bounds(cx, "crumb-team").is_some(), "⌃⌘1 switches to it");
    }

    #[gpui::test]
    fn the_vault_menu_closed_gives_the_keyboard_back(cx: &mut TestAppContext) {
        // Escape, or a click away from it: the window's keys work at once, no other click needed.
        let (_personal, _work, _settings, cx) = two_vaults(cx);
        click(cx, "vault-switcher");
        cx.simulate_keystrokes("escape");
        redraw(cx);
        cx.simulate_keystrokes("ctrl-cmd-2");
        redraw(cx);
        assert!(bounds(cx, "crumb-team").is_some(), "after Escape");
        click(cx, "vault-switcher");
        let away = bounds(cx, "vault-switcher").unwrap().center() + gpui::point(px(0.), px(600.));
        cx.simulate_click(away, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "vault-menu").is_none());
        cx.simulate_keystrokes("ctrl-cmd-1");
        redraw(cx);
        assert!(bounds(cx, "crumb-alpha").is_some(), "after a click away");
    }

    #[gpui::test]
    fn a_vault_switched_to_from_the_menu_comes_back_with_its_keys(cx: &mut TestAppContext) {
        // Switched away by a click in the menu, then back with the keys: the keys still work.
        let (_personal, _work, _settings, cx) = two_vaults(cx);
        click(cx, "vault-switcher");
        click(cx, "vault-row-1");
        assert!(bounds(cx, "crumb-team").is_some(), "switched by the menu");
        cx.simulate_keystrokes("ctrl-cmd-1");
        redraw(cx);
        assert!(bounds(cx, "crumb-alpha").is_some(), "back with the keys");
        cx.simulate_keystrokes("ctrl-cmd-2");
        redraw(cx);
        assert!(bounds(cx, "crumb-team").is_some(), "and the keys work there");
    }

    #[gpui::test]
    fn a_vault_renamed_gives_the_keyboard_back_to_its_menu(cx: &mut TestAppContext) {
        // Return keeps the name, Escape leaves it; either way the menu has the keys again, so
        // Escape closes it and the window's keys work.
        let (_personal, _work, _settings, cx) = two_vaults(cx);
        for (key, name) in [("enter", "personalhome"), ("escape", "personalhome")] {
            vault_menu(cx, 0);
            click(cx, "vault-rename");
            cx.simulate_input("home");
            cx.simulate_keystrokes(key);
            redraw(cx);
            assert_eq!(vault_names(cx)[0], name, "{key}");
            assert!(bounds(cx, "vault-menu").is_some(), "{key}: the menu stays");
            cx.simulate_keystrokes("escape");
            redraw(cx);
            assert!(bounds(cx, "vault-menu").is_none(), "{key}: then Escape closes it");
        }
        cx.simulate_keystrokes("ctrl-cmd-2");
        redraw(cx);
        assert!(bounds(cx, "crumb-team").is_some(), "the window's keys work");
    }

    #[gpui::test]
    fn a_vault_let_go_with_escape_stays_where_it_was(cx: &mut TestAppContext) {
        let (_personal, _work, settings, cx) = two_vaults(cx);
        let before = std::fs::read_to_string(&settings).unwrap();
        drag_vault(cx, 1, 0, true);
        assert_eq!(vault_names(cx), ["personal", "work"], "Escape: where it started");
        assert!(bounds(cx, "vault-veil").is_none(), "no longer veiled");
        assert!(bounds(cx, "vault-menu").is_some(), "Escape let go of the drag, not the menu");
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), before, "nothing written");
    }

    #[gpui::test]
    fn an_order_that_cannot_be_written_goes_back_and_says_why(cx: &mut TestAppContext) {
        let (_personal, _work, settings, cx) = two_vaults(cx);
        std::fs::write(&settings, "not json").unwrap();
        drag_vault(cx, 1, 0, false);
        let back = crate::test_support::until(|| {
            redraw(cx);
            vault_names(cx) == ["personal", "work"]
        });
        assert!(back, "put back");
        let said =
            cx.update(|_, cx| crate::vaults::trouble(cx).map(|(said, _)| said.words.clone())).unwrap_or_default();
        assert!(said.starts_with("The vaults are back in their order"), "{said}");
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "not json", "left as it was");
    }

    #[gpui::test]
    fn removing_a_vault_ends_the_programs_in_its_spaces(cx: &mut TestAppContext) {
        let (_personal, _work, _settings, cx) = two_vaults(cx);
        // A space of the other vault, its shell running, then that vault left behind.
        cx.simulate_keystrokes("ctrl-cmd-2");
        redraw(cx);
        let workspace =
            cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().shown().unwrap().workspace.clone().unwrap().1);
        let x = TaskId::parse("x").unwrap();
        workspace.update_in(cx, |w, window, cx| w.open_task(&x, window, cx));
        let started = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| w.space(&x)?.read(cx).focused_terminal()?.read(cx).pid())
        };
        let mut pid = None;
        crate::test_support::until(|| {
            redraw(cx);
            pid = started(cx);
            pid.is_some()
        });
        let pid = pid.expect("its shell runs");
        cx.simulate_keystrokes("ctrl-cmd-1");
        redraw(cx);
        drop(workspace);
        vault_menu(cx, 1);
        click(cx, "vault-remove");
        cx.simulate_keystrokes("cmd-backspace");
        // Still there: a process that has ended but is not reaped yet (a zombie) counts as gone.
        let alive = |pid: u32| {
            let out = std::process::Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).run();
            let stat = String::from_utf8_lossy(&out.stdout);
            !stat.trim().is_empty() && !stat.trim().starts_with('Z')
        };
        let ended = crate::test_support::until(|| {
            redraw(cx);
            !alive(pid)
        });
        assert!(ended, "its shell ended with the vault");
    }

    #[gpui::test]
    fn removing_a_vault_saves_what_its_task_files_have_not_yet(cx: &mut TestAppContext) {
        let (_personal, work, _settings, cx) = two_vaults(cx);
        cx.simulate_keystrokes("ctrl-cmd-2");
        redraw(cx);
        let workspace =
            cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().shown().unwrap().workspace.clone().unwrap().1);
        let x = TaskId::parse("x").unwrap();
        workspace.update_in(cx, |w, window, cx| w.open_task(&x, window, cx));
        let mut view = None;
        crate::test_support::until(|| {
            redraw(cx);
            view = workspace.read_with(cx, |w, cx| w.space(&x).and_then(|space| space.read(cx).task_file().cloned()));
            view.is_some()
        });
        let view = view.expect("its task file open");
        // Typed, and the vault removed before the text has held still long enough to save itself.
        let editor = view.read_with(cx, |view, _| view.editor().clone());
        editor.update_in(cx, |editor, window, cx| {
            let typed = format!("{}\nwritten just before\n", editor.value());
            editor.set_value(typed, window, cx);
        });
        cx.simulate_keystrokes("ctrl-cmd-1");
        redraw(cx);
        drop((view, editor, workspace));
        vault_menu(cx, 1);
        click(cx, "vault-remove");
        cx.simulate_keystrokes("cmd-backspace");
        let saved = crate::test_support::until(|| {
            redraw(cx);
            std::fs::read_to_string(work.0.join("boards/team/x.md"))
                .is_ok_and(|text| text.contains("written just before"))
        });
        assert!(saved, "kept, as closing its tab keeps it");
    }

    #[gpui::test]
    fn removing_the_vault_shown_switches_to_the_next_first(cx: &mut TestAppContext) {
        let (personal, _work, _settings, cx) = two_vaults(cx);
        vault_menu(cx, 0);
        click(cx, "vault-remove");
        cx.simulate_keystrokes("cmd-backspace");
        redraw(cx);
        assert!(bounds(cx, "crumb-team").is_some(), "the next vault shown");
        assert!(oyez_core::vault::is_vault(&personal.0));
    }

    #[gpui::test]
    fn a_vault_is_renamed_in_its_row(cx: &mut TestAppContext) {
        let (_personal, _work, settings, cx) = two_vaults(cx);
        vault_menu(cx, 1);
        click(cx, "vault-rename");
        assert!(bounds(cx, "vault-rename-field").is_some(), "its name, a field in its row");
        cx.simulate_keystrokes("cmd-a");
        cx.simulate_input("team");
        cx.simulate_keystrokes("enter");
        redraw(cx);
        assert_eq!(cx.update(|_, cx| crate::vaults::known(cx)[1].name.clone()), "team");
        assert!(
            crate::test_support::until(|| {
                redraw(cx);
                oyez_core::settings::load(&settings).unwrap().vaults[1].name == "team"
            }),
            "kept on this Mac"
        );
    }

    #[gpui::test]
    fn push_first_pushes_and_the_line_goes(cx: &mut TestAppContext) {
        let (_personal, work, _settings, cx) = two_vaults(cx);
        let remote = TempDir::new();
        git(&remote.0, &["init", "-q", "--bare"]);
        for args in [
            &["init", "-q"][..],
            &["-c", "user.name=W", "-c", "user.email=w@x", "-c", "commit.gpgsign=false", "add", "boards"],
            &["-c", "user.name=W", "-c", "user.email=w@x", "-c", "commit.gpgsign=false", "commit", "-q", "-m", "first"],
            &["remote", "add", "origin", remote.0.to_str().unwrap()],
        ] {
            git(&work.0, args);
        }
        vault_menu(cx, 1);
        click(cx, "vault-remove");
        assert!(
            crate::test_support::until(|| {
                redraw(cx);
                bounds(cx, "remove-vault-unpushed").is_some()
            }),
            "its commit, not pushed"
        );
        click(cx, "remove-vault-push");
        assert!(
            crate::test_support::until(|| {
                redraw(cx);
                let mut said = |selector| bounds(cx, selector).is_some();
                !said("remove-vault-unpushed") && !said("remove-vault-pushing") && said("remove-vault")
            }),
            "pushed, counted again: nothing left to say"
        );
    }

    #[gpui::test]
    fn add_vault_says_what_is_missing(cx: &mut TestAppContext) {
        let personal = TempDir::vault(FILES);
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let cx = open(cx, &personal);
        add_vault_sheet(cx);
        cx.simulate_keystrokes("cmd-enter");
        redraw(cx);
        assert!(bounds(cx, "add-vault-error").is_some(), "a clone wants its remote");
        cx.simulate_keystrokes("escape");
        redraw(cx);
        assert!(bounds(cx, "add-vault").is_none(), "escape closes it");
        add_vault_sheet(cx);
        let cross = bounds(cx, "add-vault-close").expect("the header's cross").center();
        cx.simulate_click(cross, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "add-vault").is_none(), "so does its cross");
    }

    #[gpui::test]
    fn the_switcher_says_where_to_switch_and_its_menu_switches(cx: &mut TestAppContext) {
        use oyez_core::agents::Report;
        use oyez_core::settings::KnownVault;
        use oyez_core::space::PaneId;
        let personal = TempDir::vault(FILES);
        let work = TempDir::vault(&[("boards/team/x.md", "---\nstatus: todo\n---\n# X\n")]);
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
            let known = [("personal", &personal), ("work", &work)]
                .map(|(name, vault)| KnownVault { name: name.into(), path: vault.0.clone() });
            crate::vaults::know(known.to_vec(), None, cx);
        });
        let cx = open(cx, &personal);
        cx.update(|_, cx| crate::vaults::open_others(cx));
        assert!(crate::test_support::until(|| {
            redraw(cx);
            cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all().len()) == 2
        }));
        assert!(bounds(cx, "vault-switcher").is_some(), "at the top of the sidebar");
        assert!(bounds(cx, "vault-switcher-dot").is_none(), "nothing waits elsewhere");
        let agents = cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all()[1].model.read(cx).agents().clone());
        let x = TaskId::parse("x").unwrap();
        agents.update(cx, |agents, cx| {
            agents.opened(&x, PaneId(0));
            agents.report(&x, PaneId(0), Report::NeedsYou, std::time::SystemTime::now(), cx).unwrap();
        });
        redraw(cx);
        assert!(bounds(cx, "vault-switcher-dot").is_some(), "another vault waits on you: its dot");
        // As `oyez-board` draws it: 12 px under the sidebar's top, 30 px tall, the boards 8 px
        // below it.
        let (button, first_board) = (bounds(cx, "vault-switcher").unwrap(), bounds(cx, "sidebar-alpha").unwrap());
        assert_eq!(button.size.height, px(30.0));
        assert_eq!(first_board.origin.y - (button.origin.y + button.size.height), px(8.0));
        let sidebar_top = button.origin.y - px(12.0);
        assert_eq!(sidebar_top, px(crate::theme::layout::TITLE_BAR_HEIGHT), "under the title bar");
        let switcher = button.center();
        cx.simulate_click(switcher, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "vault-menu").is_some(), "its menu");
        // `oyez-vault-menu`: a name, a dot an agent, its key; the current one checked.
        assert!(bounds(cx, "vault-dot-1-0").is_some() && bounds(cx, "vault-dot-0-0").is_none(), "each vault's agents");
        assert!(bounds(cx, "vault-key-1").is_some() && bounds(cx, "vault-key-0").is_none());
        assert!(bounds(cx, "vault-check-0").is_some() && bounds(cx, "vault-check-1").is_none());
        for item in ["vault-open-folder", "vault-clone", "vault-show-in-finder"] {
            assert!(bounds(cx, item).is_some(), "{item}");
        }
        cx.simulate_keystrokes("escape");
        redraw(cx);
        assert!(bounds(cx, "vault-menu").is_none(), "escape closes it");
        cx.simulate_click(switcher, Modifiers::default());
        redraw(cx);
        let other = bounds(cx, "vault-row-1").expect("the other vault's row").center();
        cx.simulate_click(other, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "crumb-team").is_some(), "switched to it");
        assert!(bounds(cx, "vault-menu").is_none());
    }

    #[gpui::test]
    fn the_vaults_not_shown_open_behind_their_files_read_off_the_ui_thread(cx: &mut TestAppContext) {
        use oyez_core::settings::KnownVault;
        let (personal, work) = (TempDir::vault(FILES), TempDir::vault(FILES));
        let gone = personal.0.join("not-a-vault");
        cx.update(|cx| {
            let known = [personal.0.clone(), work.0.clone(), gone].map(|path| KnownVault { name: "v".into(), path });
            crate::vaults::know(known.to_vec(), None, cx);
        });
        let cx = open(cx, &personal);
        cx.update(|_, cx| crate::vaults::open_others(cx));
        let opened = crate::test_support::until(|| {
            redraw(cx);
            cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all().len()) == 2
        });
        assert!(opened, "the other vault open; a folder that is not a vault is not");
        let boards =
            cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all()[1].model.read(cx).vault().boards().count());
        assert_eq!(boards, 2, "its files read");
    }

    #[gpui::test]
    fn command_q_with_an_agent_working_asks_in_the_window_rather_than_quitting(cx: &mut TestAppContext) {
        use oyez_core::agents::{Detail, Report};
        use oyez_core::space::PaneId;
        let vault = TempDir::vault(FILES);
        let left = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
            // As at launch: ⌘Q heard app-wide.
            crate::quitting::init(cx);
            let record = left.clone();
            let call: crate::away::Call = std::rc::Rc::new(move |leave, _| record.borrow_mut().push(leave));
            cx.set_global(crate::away::Leaving(call));
        });
        let cx = open(cx, &vault);
        let (agents, workspace) = cx.update(|_, cx| {
            let open = &cx.global::<crate::vaults::Vaults>().all()[0];
            (open.model.read(cx).agents().clone(), open.workspace.clone().unwrap().1)
        });
        let one = TaskId::parse("one").unwrap();
        agents.update(cx, |agents, cx| {
            agents.opened(&one, PaneId(0));
            let pi = Detail { harness: Some("pi".into()), ..Detail::default() };
            agents.report_with(&one, PaneId(0), Report::Working, pi, std::time::SystemTime::now(), cx).unwrap();
        });
        cx.simulate_keystrokes("cmd-q");
        redraw(cx);
        assert!(left.borrow().is_empty(), "it did not quit: {:?}", left.borrow());
        assert!(workspace.read_with(cx, |w, _| w.is_asking_to_quit()), "it asks, naming the agent");
    }

    #[gpui::test]
    fn agents_back_at_launch_start_in_every_vault_behind_the_window(cx: &mut TestAppContext) {
        use oyez_core::settings::KnownVault;
        use oyez_core::space::{Layout, PaneId};
        use oyez_core::space_file::{AgentSession, SavedPane, SavedSpace};
        let (personal, work) = (TempDir::vault(FILES), TempDir::vault(FILES));
        for vault in [&personal, &work] {
            // Typed into its pane's shell, as an agent's own resume command is: harmless here.
            let agent = AgentSession { harness: Some("pi".into()), resume: "true".into(), seen: false };
            let pane = SavedPane { agent: Some(agent), ..SavedPane::default() };
            let saved = SavedSpace { layout: Layout::default(), panes: [(PaneId(0), pane)].into(), arrange: None };
            oyez_core::space_file::save(&vault.0, &TaskId::parse("two").unwrap(), &saved).unwrap();
        }
        cx.update(|cx| {
            let known = [&personal, &work].map(|vault| KnownVault { name: "v".into(), path: vault.0.clone() });
            crate::vaults::know(known.to_vec(), None, cx);
            let agents = oyez_core::settings::Agents { back_at_launch: true, ..Default::default() };
            crate::prefs::know_agents(agents, cx);
        });
        let cx = open(cx, &personal);
        cx.update(|_, cx| crate::vaults::open_others(cx));
        let two = TaskId::parse("two").unwrap();
        let started = |at: usize, cx: &mut VisualTestContext| {
            cx.update(|_, cx| {
                let vaults = cx.global::<crate::vaults::Vaults>();
                let workspace = vaults.all().get(at).and_then(|open| open.workspace.clone());
                workspace.is_some_and(|(_, workspace)| workspace.read(cx).space(&two).is_some())
            })
        };
        let back = crate::test_support::until(|| {
            redraw(cx);
            started(0, cx) && started(1, cx)
        });
        assert!(back, "each vault's agent back in its space, the vault not shown's made behind");
        let shown = cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().shown().map(|open| open.root.clone()));
        assert_eq!(shown, Some(personal.0.canonicalize().unwrap()), "the window still shows where it was");
    }

    #[gpui::test]
    fn a_task_file_s_preview_is_selected_and_copied_with_command_c(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton, point, px};
        let vault = TempDir::vault(&[("boards/alpha/one.md", "---\nstatus: todo\n---\n# One\n\nCopy this line.\n")]);
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let cx = open(cx, &vault);
        let workspace = cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all()[0].workspace.clone().unwrap().1);
        let one = TaskId::parse("one").unwrap();
        workspace.update_in(cx, |w, window, cx| w.open_task(&one, window, cx));
        let mut space = None;
        crate::test_support::until(|| {
            redraw(cx);
            space = workspace.read_with(cx, |w, _| w.space(&one).cloned());
            space.is_some()
        });
        let space = space.expect("its space");
        let view = match space.read_with(cx, |space, _| space.task_file().cloned()) {
            Some(view) => view,
            None => {
                cx.simulate_keystrokes("cmd-shift-e");
                redraw(cx);
                space.read_with(cx, |space, _| space.task_file().cloned()).expect("the task file")
            }
        };
        view.update_in(cx, |view, window, cx| window.focus(&view.focus_handle(cx), cx));
        if !view.read_with(cx, |view, _| view.previewing()) {
            cx.simulate_keystrokes("cmd-e");
        }
        redraw(cx);
        let preview = bounds(cx, "task-preview").expect("its preview");
        let first = bounds(cx, "preview-block-0").expect("its first block");
        let from = point(first.left() + px(1.), first.center().y);
        let to = point(preview.right() - px(1.), preview.bottom() - px(1.));
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        redraw(cx);
        let selected = cx.update(gpui_base::TextSelection::selected_text);
        assert!(selected.contains("Copy this line."), "the drag selects: {selected:?}");
        cx.simulate_keystrokes("cmd-c");
        let copied = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
        assert!(copied.contains("Copy this line."), "{copied:?}");
        // Its text again: ⌘C is the editor's own.
        cx.simulate_keystrokes("cmd-e");
        redraw(cx);
        cx.simulate_keystrokes("cmd-a cmd-c");
        let copied = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
        assert!(copied.contains("status: todo"), "the file's text, as written: {copied:?}");
    }

    #[gpui::test]
    fn ctrl_cmd_digits_switch_vaults_and_a_vault_comes_back_as_it_was(cx: &mut TestAppContext) {
        use oyez_core::agents::Report;
        use oyez_core::settings::KnownVault;
        use oyez_core::space::PaneId;
        let personal = TempDir::vault(FILES);
        let work = TempDir::vault(&[("boards/team/x.md", "---\nstatus: todo\n---\n# X\n")]);
        let settings = personal.0.join("settings-of-this-mac.json");
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
            let known = [&personal, &work].map(|vault| KnownVault { name: "v".into(), path: vault.0.clone() });
            crate::vaults::know(known.to_vec(), Some(settings.clone()), cx);
        });
        let cx = open(cx, &personal);
        assert!(bounds(cx, "crumb-alpha").is_some(), "the first vault's board");
        let first = cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all()[0].workspace.clone().unwrap().1);
        // You look at a task's space in the first vault, the window in front.
        cx.update(|window, _| window.activate_window());
        let one = TaskId::parse("one").unwrap();
        first.update_in(cx, |w, window, cx| w.open_task(&one, window, cx));
        let started = crate::test_support::until(|| {
            redraw(cx);
            first.read_with(cx, |w, _| w.space(&one).is_some())
        });
        assert!(started);
        let typing_in = cx.update(|window, cx| window.focused(cx));
        assert!(typing_in.is_some());
        cx.simulate_keystrokes("ctrl-cmd-2");
        redraw(cx);
        assert!(bounds(cx, "crumb-team").is_some(), "the second vault's board");
        assert_eq!(
            oyez_core::settings::load(&settings).ok().and_then(|s| s.current().map(PathBuf::from)),
            Some(work.0.clone()),
            "remembered for the next launch"
        );
        // An agent of the vault switched away from finishes a turn: not seen, it waits on you; and
        // again once the window has been behind another app and back.
        let agents = first.read_with(cx, |w, cx| w.model().read(cx).agents().clone());
        let turn = |cx: &mut VisualTestContext| {
            agents.update(cx, |agents, cx| {
                for report in [Report::Working, Report::Done] {
                    agents.report(&one, PaneId(0), report, std::time::SystemTime::now(), cx).unwrap();
                }
            });
            redraw(cx);
            agents.read_with(cx, |a, _| a.agents().counts().1)
        };
        assert_eq!(turn(cx), 1, "just switched away: not seen");
        cx.deactivate_window();
        cx.update(|window, _| window.activate_window());
        redraw(cx);
        assert_eq!(turn(cx), 1, "a vault not shown sees nothing");
        cx.simulate_keystrokes("ctrl-cmd-1");
        redraw(cx);
        assert!(bounds(cx, "crumb-alpha").is_some(), "back");
        let again = cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all()[0].workspace.clone().unwrap().1);
        assert_eq!(again.entity_id(), first.entity_id(), "the same workspace: nothing reloaded");
        assert_eq!(cx.update(|window, cx| window.focused(cx)), typing_in, "the keyboard where it was");
        cx.simulate_keystrokes("ctrl-cmd-9");
        redraw(cx);
        assert!(bounds(cx, "crumb-alpha").is_some(), "no ninth vault: nothing moves");
        // And the keys keep switching, every time (David, 7 December 2026: only once).
        for (keys, board) in [("ctrl-cmd-2", "crumb-team"), ("ctrl-cmd-1", "crumb-alpha"), ("ctrl-cmd-2", "crumb-team")]
        {
            cx.simulate_keystrokes(keys);
            redraw(cx);
            assert!(bounds(cx, board).is_some(), "{keys}: {board}");
        }
        // Left with the keyboard on nothing, it comes back on the workspace, its keys working.
        first.update(cx, |workspace, cx| workspace.hidden(None, cx));
        for (keys, board) in [("ctrl-cmd-1", "crumb-alpha"), ("ctrl-cmd-2", "crumb-team")] {
            cx.simulate_keystrokes(keys);
            redraw(cx);
            assert!(bounds(cx, board).is_some(), "{keys}: {board}, from nothing focused");
        }
        // Left on a pane an agent closes meanwhile (its spaces run behind), the same.
        cx.simulate_keystrokes("ctrl-cmd-1");
        redraw(cx);
        first.update_in(cx, |w, window, cx| w.open_task(&one, window, cx));
        redraw(cx);
        cx.simulate_keystrokes("cmd-d");
        redraw(cx);
        let panes = first.read_with(cx, |w, cx| w.space(&one).unwrap().read(cx).shown_panes().len());
        assert_eq!(panes, 2, "split in the space shown again");
        cx.simulate_keystrokes("ctrl-cmd-2");
        redraw(cx);
        let space = first.read_with(cx, |w, _| w.space(&one).cloned()).unwrap();
        let closed = space.update_in(cx, |space, window, cx| space.close_pane_for(None, PaneId(1), window, cx));
        assert!(closed.is_ok(), "{closed:?}");
        redraw(cx);
        for (keys, board) in [("ctrl-cmd-1", "crumb-alpha"), ("ctrl-cmd-2", "crumb-team")] {
            cx.simulate_keystrokes(keys);
            redraw(cx);
            assert!(bounds(cx, board).is_some(), "{keys}: {board}, from a pane gone");
        }
    }

    #[gpui::test]
    fn a_vault_not_shown_runs_its_hooks_and_asks_only_once_shown(cx: &mut TestAppContext) {
        use oyez_core::settings::KnownVault;
        use oyez_core::windows::Location;
        let personal = TempDir::vault(FILES);
        let work = TempDir::vault(&[
            (
                "boards/team/board.yml",
                "columns: [todo, review, done]\nhooks:\n  on_status:\n    review: [\"touch $OYEZ_VAULT/ran-review\"]\n    done: [\"touch $OYEZ_VAULT/ran-done\"]\n",
            ),
            ("boards/team/x.md", "---\nstatus: todo\n---\n# X\n"),
        ]);
        let x = TaskId::parse("x").unwrap();
        let trusted = oyez_core::hook_trust::Trusted {
            board: "team".into(),
            column: "done".into(),
            cmd: "touch $OYEZ_VAULT/ran-done".into(),
        };
        oyez_core::hook_trust::trust(&work.0, &trusted).unwrap();
        oyez_core::windows::save(&work.0, &[Location::Space(x.clone())]).unwrap();
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
            let known = [&personal, &work].map(|vault| KnownVault { name: "v".into(), path: vault.0.clone() });
            crate::vaults::know(known.to_vec(), None, cx);
        });
        let cx = open(cx, &personal);
        cx.update(|_, cx| crate::vaults::open_others(cx));
        let until = |cx: &mut VisualTestContext, done: &dyn Fn(&mut VisualTestContext) -> bool| {
            crate::test_support::until(|| {
                redraw(cx);
                done(cx)
            })
        };
        assert!(until(cx, &|cx| cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all().len()) == 2));
        // An agent moves the task in the vault not shown: the trusted hook runs there.
        crate::test_support::write(work.0.join("boards/team/x.md"), "---\nstatus: done\n---\n# X\n");
        assert!(until(cx, &|_| work.0.join("ran-done").exists()), "its hook ran, the vault not shown");
        // One not trusted waits to be asked: never over the vault you are looking at.
        crate::test_support::write(work.0.join("boards/team/x.md"), "---\nstatus: review\n---\n# X\n");
        let shown = cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all()[0].workspace.clone().unwrap().1);
        let behind = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all()[1].workspace.clone().map(|(_, w)| w))
        };
        assert!(until(cx, &|cx| behind(cx).is_some_and(|w| w.read_with(cx, |w, _| w.is_moving(&x)))));
        for _ in 0..20 {
            redraw(cx);
        }
        assert!(shown.read_with(cx, |w, _| w.confirming().is_none()), "not over the vault shown");
        assert!(behind(cx).unwrap().read_with(cx, |w, _| w.confirming().is_none()), "nor taking its keys");
        assert!(!work.0.join("ran-review").exists());
        // Shown: where it last was, and asked.
        cx.simulate_keystrokes("ctrl-cmd-2");
        assert!(until(cx, &|cx| behind(cx).unwrap().read_with(cx, |w, _| w.confirming().is_some())), "asked");
        assert_eq!(behind(cx).unwrap().read_with(cx, |w, _| w.current().clone()), Location::Space(x));
    }

    #[gpui::test]
    fn a_hook_failing_in_a_vault_not_shown_is_said_in_the_one_shown_and_leads_there(cx: &mut TestAppContext) {
        use oyez_core::settings::KnownVault;
        use oyez_core::windows::Location;
        let personal = TempDir::vault(FILES);
        let work = TempDir::vault(&[
            (
                "boards/team/board.yml",
                "columns: [todo, done]\nhooks:\n  on_status:\n    done:\n      - name: tests\n        cmd: exit 3\n",
            ),
            ("boards/team/x.md", "---\nstatus: todo\n---\n# X\n"),
        ]);
        let x = TaskId::parse("x").unwrap();
        let trusted =
            oyez_core::hook_trust::Trusted { board: "team".into(), column: "done".into(), cmd: "exit 3".into() };
        oyez_core::hook_trust::trust(&work.0, &trusted).unwrap();
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
            let known = [("personal", &personal), ("work", &work)]
                .map(|(name, vault)| KnownVault { name: name.into(), path: vault.0.clone() });
            crate::vaults::know(known.to_vec(), None, cx);
        });
        let cx = open(cx, &personal);
        cx.update(|_, cx| crate::vaults::open_others(cx));
        let until = |cx: &mut VisualTestContext, done: &dyn Fn(&mut VisualTestContext) -> bool| {
            crate::test_support::until(|| {
                redraw(cx);
                done(cx)
            })
        };
        assert!(until(cx, &|cx| cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all().len()) == 2));
        assert!(bounds(cx, "stopped-elsewhere-x").is_none());
        // An agent moves the task in the vault not shown: its trusted hook fails there.
        crate::test_support::write(work.0.join("boards/team/x.md"), "---\nstatus: done\n---\n# X\n");
        assert!(until(cx, &|cx| bounds(cx, "stopped-elsewhere-x").is_some()), "said in the vault shown");
        let said = cx.update(|_, cx| crate::window::stopped_elsewhere_words(cx));
        assert_eq!(said, [("work".to_string(), x.clone(), "tests failed: exit 3".to_string())]);
        assert!(in_a_notice(cx, "stopped-elsewhere-x"));
        let at = bounds(cx, "stopped-elsewhere-x-open").expect("Open, to go there").center();
        cx.simulate_click(at, Modifiers::default());
        let behind = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all()[1].workspace.clone().map(|(_, w)| w))
        };
        assert!(
            until(cx, &|cx| behind(cx)
                .is_some_and(|w| w.read_with(cx, |w, _| w.current() == &Location::Space(x.clone())))),
            "there: its vault, its task"
        );
        let on_its_pane = |cx: &mut VisualTestContext| {
            behind(cx).is_some_and(|w| {
                w.read_with(cx, |w, cx| {
                    w.space(&x).is_some_and(|space| {
                        let space = space.read(cx);
                        space.hooks().is_some_and(|(tab, _)| tab == space.focused_tab())
                    })
                })
            })
        };
        assert!(until(cx, &on_its_pane), "on the failure's pane, focused, as Show output lands");
        assert!(bounds(cx, "stopped-elsewhere-x").is_none(), "said there as any stopped move is");
    }

    #[gpui::test]
    fn a_panic_last_time_is_said_once_with_its_report(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let crashes = TempDir::new();
        let report = oyez_core::crashes::keep(&crashes.0, "oyez panicked", std::time::SystemTime::now()).unwrap();
        let cx = open(cx, &vault);
        cx.update(|_, cx| crate::crashes::look(&crashes.0, cx));
        let until = |cx: &mut VisualTestContext, done: &dyn Fn(&mut VisualTestContext) -> bool| {
            crate::test_support::until(|| {
                redraw(cx);
                done(cx)
            })
        };
        assert!(until(cx, &|cx| in_a_notice(cx, "crash-notice")), "said in a notice");
        let at = bounds(cx, "crash-notice-show-report").unwrap().center();
        cx.simulate_click(at, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "crash-notice").is_none(), "said once");
        assert_eq!(oyez_core::crashes::unseen(&crashes.0), None, "not said at the next launch");
        assert!(report.exists(), "kept, to read");
        assert_eq!(cx.opened_url(), None, "shown in Finder, not reported");
    }

    #[gpui::test]
    fn a_panic_s_card_closed_is_not_said_at_the_next_launch_either(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let crashes = TempDir::new();
        let report = oyez_core::crashes::keep(&crashes.0, "oyez panicked", std::time::SystemTime::now()).unwrap();
        let cx = open(cx, &vault);
        cx.update(|_, cx| crate::crashes::look(&crashes.0, cx));
        assert!(crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "crash-notice-close").is_some()
        }));
        let at = bounds(cx, "crash-notice-close").unwrap().center();
        cx.simulate_click(at, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "crash-notice").is_none(), "closed");
        assert!(crate::test_support::until(|| oyez_core::crashes::unseen(&crashes.0).is_none()), "said");
        assert!(report.exists(), "kept, to read");
    }

    #[gpui::test]
    fn a_panic_last_time_is_reported_as_a_new_issue_with_its_report(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let crashes = TempDir::new();
        let said = oyez_core::crashes::report("index out of bounds", None, "0.4.0", "  0: main\n");
        oyez_core::crashes::keep(&crashes.0, &said, std::time::SystemTime::now()).unwrap();
        let cx = open(cx, &vault);
        cx.update(|_, cx| crate::crashes::look(&crashes.0, cx));
        let until = |cx: &mut VisualTestContext, done: &dyn Fn(&mut VisualTestContext) -> bool| {
            crate::test_support::until(|| {
                redraw(cx);
                done(cx)
            })
        };
        assert!(until(cx, &|cx| bounds(cx, "crash-notice-report-it").is_some()), "beside show report");
        let at = bounds(cx, "crash-notice-report-it").unwrap().center();
        cx.simulate_click(at, Modifiers::default());
        assert!(until(cx, &|cx| cx.opened_url().is_some()), "the browser, once the report is read");
        let url = cx.opened_url().unwrap();
        assert!(url.starts_with(oyez_core::feedback::ISSUES), "{url}");
        assert!(url.contains("index%20out%20of%20bounds"), "its report: {url}");
        assert!(bounds(cx, "crash-notice").is_none(), "said once");
        assert_eq!(oyez_core::crashes::unseen(&crashes.0), None, "not said at the next launch");
    }

    #[gpui::test]
    fn a_newer_oyez_is_said_at_the_right_with_its_update_and_stays_when_it_fails(cx: &mut TestAppContext) {
        use crate::updates::{Line, say};
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        let release = oyez_core::updates::Release {
            version: oyez_core::updates::Version::parse("0.4.0").unwrap(),
            headline: "Reorder kanban boards".into(),
            notes: "https://oyez.sh/releases/0.4.0".into(),
            earlier: vec![],
            dmg: None,
        };
        cx.update(|_, cx| say(Line::Out(release), cx));
        redraw(cx);
        let said = bounds(cx, "update-said").expect("said");
        let update = bounds(cx, "update-oyez").expect("its update, to click");
        let window = cx.update(|window, _| window.bounds().size.width);
        assert!(said.right() <= update.left(), "the words, then update");
        assert!(said.left() > window / 2., "at the status bar's right, with the sync");
        cx.update(|_, cx| {
            crate::updates::update_failed("oyez could not update itself: Homebrew took more than 10 minutes.", cx)
        });
        redraw(cx);
        assert!(in_a_notice(cx, "update-failed"), "a failed update is said, in a notice");
        assert!(bounds(cx, "update-oyez").is_some(), "its release still said, to try again");
    }

    #[gpui::test]
    fn a_newer_oyez_installed_offers_restart_and_asking_first_says_what_it_would_stop(cx: &mut TestAppContext) {
        use crate::updates::{Line, say};
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        let to = oyez_core::updates::Version::parse("0.4.0").unwrap();
        cx.update(|_, cx| say(Line::Installed(to), cx));
        redraw(cx);
        let said = bounds(cx, "update-said").expect("said");
        let restart = bounds(cx, "update-restart").expect("its restart, to click");
        assert!(said.right() <= restart.left(), "the words, then restart");
        cx.update(|_, cx| say(Line::RestartAsks { to, said: "2 agents working".into() }, cx));
        redraw(cx);
        let anyway = bounds(cx, "update-restart-anyway").expect("restart anyway, to click");
        assert!(bounds(cx, "update-said").unwrap().right() <= anyway.left());
        assert!(bounds(cx, "update-restart").is_none());
        cx.update(|_, cx| say(Line::Installed(to), cx));
        cx.update(|_, cx| {
            crate::updates::restart_failed("oyez could not open again (gone): quit it, then open it yourself.", cx)
        });
        redraw(cx);
        assert!(in_a_notice(cx, "update-failed"), "a restart that could not start, in a notice");
        assert!(bounds(cx, "update-restart").is_some(), "restart still said, to try again");
    }

    #[gpui::test]
    fn an_update_that_failed_says_why_at_the_left_with_its_download(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        let said = "oyez updates itself only from Applications: move it there, or download the update by hand.";
        cx.update(|_, cx| crate::updates::update_failed(said, cx));
        redraw(cx);
        let failed = bounds(cx, "update-failed-words").expect("why");
        let download = bounds(cx, "update-failed-download").expect("the release's page, to do it by hand");
        assert!(in_a_notice(cx, "update-failed"), "in a notice");
        assert!(failed.bottom() <= download.top(), "why, then download under it");
    }

    #[gpui::test]
    fn hovering_a_newer_oyez_shows_what_it_brings_and_it_stays_while_the_pointer_goes_onto_it(cx: &mut TestAppContext) {
        use crate::updates::{Line, say};
        use oyez_core::updates::{Earlier, Release, Version};
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        let release = Release {
            version: Version::parse("9.0.0").unwrap(),
            headline: "Agents keep working when the app quits, a clearer Agents settings page, and every board opens where you left it, its notice selected".into(),
            notes: "https://oyez.sh/docs/releases/9.0.0".into(),
            earlier: vec![Earlier {
                version: Version::parse("8.0.0").unwrap(),
                headline: "Reorder your boards".into(),
            }],
            dmg: None,
        };
        cx.update(|_, cx| say(Line::Out(release), cx));
        redraw(cx);
        assert!(bounds(cx, "update-card").is_none(), "only under the pointer");
        let said = bounds(cx, "update-said").expect("said");
        let to = |cx: &mut VisualTestContext, at: gpui::Point<Pixels>| {
            cx.simulate_mouse_move(at, None, Modifiers::default());
            redraw(cx);
        };
        to(cx, said.center());
        let notice = bounds(cx, "update-card").expect("shown under the pointer");
        assert!(notice.bottom() <= said.top(), "above the status bar");
        let (latest, before) = (bounds(cx, "update-brings-9.0.0").unwrap(), bounds(cx, "update-brings-8.0.0").unwrap());
        assert!(latest.bottom() <= before.top(), "newest first");
        assert!(latest.size.height > before.size.height, "a long title wraps");
        assert!(latest.right() <= notice.right(), "within the notice");
        to(cx, gpui::point(said.center().x, said.top() - px(3.)));
        assert!(bounds(cx, "update-card").is_some(), "crossing to it");
        to(cx, before.center());
        assert!(bounds(cx, "update-card").is_some(), "on it");
        to(cx, gpui::point(px(5.), px(5.)));
        assert!(bounds(cx, "update-card").is_none(), "gone once the pointer leaves both");
    }

    /// What's new since 0.2.0, in 0.4.0: its two releases, newest first.
    fn whats_new() -> oyez_core::whats_new::WhatsNew {
        use oyez_core::updates::{Earlier, Version};
        let releases = [
            Earlier { version: Version::parse("0.4.0").unwrap(), headline: "oyez is open source, under MIT.".into() },
            Earlier {
                version: Version::parse("0.3.0").unwrap(),
                headline: "Every pane has a name you can say.".into(),
            },
            Earlier { version: Version::parse("0.2.0").unwrap(), headline: "Update oyez in one click.".into() },
        ];
        let last = oyez_core::whats_new::Last::Launched(Version::parse("0.2.0").unwrap());
        oyez_core::whats_new::whats_new(Version::parse("0.4.0").unwrap(), last, &releases).unwrap()
    }

    #[gpui::test]
    fn whats_new_says_its_version_at_the_right_and_a_click_opens_the_newest_notes_and_lets_it_go(
        cx: &mut TestAppContext,
    ) {
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        cx.update(|_, cx| crate::whats_new::show(Some(whats_new()), cx));
        redraw(cx);
        let open = bounds(cx, "whats-new-open").expect("new in 0.4, said");
        let close = bounds(cx, "whats-new-close").expect("its close");
        let window = cx.update(|window, _| window.bounds().size.width);
        assert!(open.left() > window / 2., "at the status bar's right");
        assert!(open.right() <= close.left(), "the words, then the close");
        assert!(bounds(cx, "whats-new-card").is_none(), "the card only under the pointer");
        cx.simulate_click(open.center(), Modifiers::default());
        redraw(cx);
        assert_eq!(cx.opened_url().as_deref(), Some("https://oyez.sh/docs/releases/0.4.0"), "the newest's notes");
        assert!(bounds(cx, "whats-new-open").is_none(), "gone once clicked");
    }

    #[gpui::test]
    fn whats_new_closed_goes_without_opening_anything(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        cx.update(|_, cx| crate::whats_new::show(Some(whats_new()), cx));
        redraw(cx);
        let close = bounds(cx, "whats-new-close").expect("its close");
        cx.simulate_click(close.center(), Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "whats-new-open").is_none(), "gone");
        assert_eq!(cx.opened_url(), None, "nothing opened");
    }

    #[gpui::test]
    fn hovering_whats_new_shows_each_release_since_the_last_launched_and_a_row_opens_its_own(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        cx.update(|_, cx| crate::whats_new::show(Some(whats_new()), cx));
        redraw(cx);
        let open = bounds(cx, "whats-new-open").expect("said");
        cx.simulate_mouse_move(open.center(), None, Modifiers::default());
        redraw(cx);
        let card = bounds(cx, "whats-new-card").expect("shown under the pointer");
        assert!(card.bottom() <= open.top(), "above the status bar");
        let (newest, before) =
            (bounds(cx, "whats-new-brings-0.4.0").unwrap(), bounds(cx, "whats-new-brings-0.3.0").unwrap());
        assert!(newest.bottom() <= before.top(), "newest first");
        assert!(bounds(cx, "whats-new-brings-0.2.0").is_none(), "only those since the last launched");
        cx.simulate_mouse_move(before.center(), None, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "whats-new-card").is_some(), "it stays while the pointer is on it");
        cx.simulate_click(before.center(), Modifiers::default());
        redraw(cx);
        assert_eq!(cx.opened_url().as_deref(), Some("https://oyez.sh/docs/releases/0.3.0"), "its own notes");
        assert!(bounds(cx, "whats-new-open").is_none(), "gone once a row is clicked");
    }

    #[gpui::test]
    fn the_done_timeline_s_range_menu_widens_and_narrows_what_it_shows(cx: &mut TestAppContext) {
        let vault = TempDir::vault(&[
            ("boards/b/board.yml", "columns: [todo, done]\n"),
            ("boards/b/recent.md", "---\nstatus: done\n---\n# Recent\n"),
            ("boards/b/old.md", "---\nstatus: done\n---\n# Old\n"),
        ]);
        let days_ago = |days: u64| std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
        for (file, at) in [("recent", days_ago(1)), ("old", days_ago(40))] {
            let path = vault.0.join(format!("boards/b/{file}.md"));
            std::fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
        }
        oyez_core::windows::save(&vault.0, &[Location::Done("b".into())]).unwrap();
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let cx = open(cx, &vault);
        let workspace = shown_workspace(cx);
        let shown = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| {
                w.timeline().map(|t| t.read(cx).rows_shown().into_iter().map(|(task, _)| task).collect::<Vec<_>>())
            })
        };
        assert!(
            crate::test_support::until(|| {
                redraw(cx);
                shown(cx) == Some(vec![TaskId::parse("recent").unwrap()])
            }),
            "the last 28 days: {:?}",
            shown(cx)
        );
        let click = |cx: &mut VisualTestContext, selector: &'static str| {
            let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector}")).center();
            cx.simulate_click(at, gpui::Modifiers::default());
            redraw(cx);
        };
        click(cx, "range-button");
        assert!(cx.debug_bounds("range-menu").is_some());
        click(cx, "range-4");
        assert_eq!(shown(cx), Some(vec![TaskId::parse("recent").unwrap(), TaskId::parse("old").unwrap()]), "all time");
        assert!(cx.debug_bounds("range-menu").is_none(), "chosen: closed");
        // Opened by a click, the keyboard still on the timeline: Escape closes it, as a click
        // elsewhere does.
        click(cx, "range-button");
        click(cx, "range-button");
        assert!(cx.debug_bounds("range-menu").is_none(), "its button again: closed, not opened again");
        click(cx, "range-button");
        cx.simulate_keystrokes("escape");
        redraw(cx);
        assert!(cx.debug_bounds("range-menu").is_none(), "Escape closes it");
        click(cx, "range-button");
        // Below the rows, at the far right: clear of the menu, and of a row a click would open.
        let (row, all) = (cx.debug_bounds("timeline-row-old").expect("a row"), cx.debug_bounds("timeline").unwrap());
        let elsewhere = gpui::point(row.right() - gpui::px(4.), all.bottom() - gpui::px(8.));
        cx.simulate_mouse_down(elsewhere, gpui::MouseButton::Left, gpui::Modifiers::default());
        redraw(cx);
        assert!(cx.debug_bounds("range-menu").is_none(), "a click elsewhere closes it");
        cx.simulate_mouse_up(elsewhere, gpui::MouseButton::Left, gpui::Modifiers::default());
        redraw(cx);
        // A custom range: typed, ↵.
        click(cx, "range-button");
        let field = workspace.read_with(cx, |w, _| w.timeline().cloned()).unwrap();
        let to = (crate::timeline::tests_support::date_days_ago(30), crate::timeline::tests_support::date_days_ago(50));
        field.update_in(cx, |view, window, cx| view.type_custom(&to.1, &to.0, window, cx));
        cx.simulate_keystrokes("enter");
        redraw(cx);
        assert_eq!(shown(cx), Some(vec![TaskId::parse("old").unwrap()]), "from 50 days ago to 30");
        click(cx, "range-button");
        field.update_in(cx, |view, window, cx| view.type_custom("31 feb 2026", "1 mar 2026", window, cx));
        cx.simulate_keystrokes("enter");
        redraw(cx);
        assert!(cx.debug_bounds("range-refused").is_some(), "a day that is not, said");
    }

    #[gpui::test]
    fn a_control_s_shortcut_is_hinted_after_a_rest_and_the_next_at_once(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        let hint = |cx: &mut VisualTestContext| cx.update(|_, cx| crate::hints::showing_words(cx));
        let sidebar = bounds(cx, "toggle-sidebar").unwrap();
        cx.simulate_mouse_move(sidebar.center(), None, Modifiers::default());
        cx.executor().advance_clock(crate::hints::DELAY - std::time::Duration::from_millis(100));
        redraw(cx);
        assert_eq!(hint(cx), None, "a pass shows nothing");
        cx.executor().advance_clock(std::time::Duration::from_millis(100));
        redraw(cx);
        assert_eq!(hint(cx).as_deref(), Some("Toggle sidebar \u{2318}B"), "the name and keys Settings has");
        let tip = bounds(cx, "shortcut-hint").expect("drawn");
        assert_eq!(tip.left(), sidebar.left(), "its left edge on the control's");
        assert!(tip.top() > sidebar.bottom(), "below it");
        cx.simulate_keystrokes("shift");
        redraw(cx);
        assert_eq!(hint(cx), None, "a key hides it");
        // A key hid it: no hint until the pointer is on a control again, and the next control has
        // its own rest. The settings gear, at the bottom: above it.
        cx.executor().advance_clock(crate::hints::DELAY);
        let settings = bounds(cx, "settings").unwrap();
        cx.simulate_mouse_move(sidebar.center() + gpui::point(gpui::px(1.), gpui::px(0.)), None, Modifiers::default());
        cx.executor().advance_clock(crate::hints::DELAY);
        redraw(cx);
        assert!(hint(cx).is_none(), "hidden by the key, until the pointer comes onto a control again");
        cx.simulate_mouse_move(settings.center(), None, Modifiers::default());
        redraw(cx);
        cx.executor().advance_clock(crate::hints::DELAY);
        redraw(cx);
        assert_eq!(hint(cx).as_deref(), Some("Settings \u{2318},"));
        let tip = bounds(cx, "shortcut-hint").expect("drawn");
        assert!(tip.bottom() < settings.top(), "no room below: above it");
        // At the window's right edge, in a space: its right edge on the control's.
        let one = TaskId::parse("one").unwrap();
        let workspace = shown_workspace(cx);
        workspace.update_in(cx, |w, window, cx| w.open_task(&one, window, cx));
        redraw(cx);
        let file = bounds(cx, "toggle-task-file").expect("the task file's toggle");
        cx.simulate_mouse_move(file.center(), None, Modifiers::default());
        cx.executor().advance_clock(crate::hints::DELAY);
        redraw(cx);
        let tip = bounds(cx, "shortcut-hint").expect("drawn");
        let window = cx.update(|window, _| window.viewport_size());
        assert_eq!(tip.right(), file.right(), "its right edge on the control's");
        assert!(tip.right() <= window.width, "inside the window");
    }

    #[gpui::test]
    fn an_agent_is_its_vault_s_even_when_another_vault_has_the_same_task(cx: &mut TestAppContext) {
        use oyez_core::agents::Report;
        use oyez_core::protocol::{Reply, Request, Sent};
        use oyez_core::space::PaneId;
        let (shown, other) = (TempDir::vault(FILES), TempDir::vault(FILES));
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let dir = crate::test_support::SocketDir::new();
        let socket = crate::socket_server::AppSocket::start(&dir.socket()).unwrap();
        cx.update(|cx| crate::agents_model::serve(&socket, cx));
        let cx = open(cx, &shown);
        let index = cx.update(|_, cx| crate::vaults::open(&other.0, cx));
        let agents_of = |index: usize, cx: &mut VisualTestContext| {
            cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all()[index].model.read(cx).agents().clone())
        };
        let (here, there) = (agents_of(0, cx), agents_of(index, cx));
        // Its opening (git, code) done first: a test runs that work on this thread, and the
        // socket would wait on it past `UI_WAIT` under a full suite's load. Routing is what's asked.
        cx.run_until_parked();
        let two = TaskId::parse("two").unwrap();
        there.update(cx, |agents, _| agents.opened(&two, PaneId(0)));
        let status =
            Request::Status { task: two.clone(), pane: PaneId(0), report: Report::Working, detail: Default::default() };
        let sent = Sent { vault: Some(other.0.clone()), secret: None, request: status };
        let path = dir.socket();
        let call = std::thread::spawn(move || oyez_core::socket::call(&path, &sent, crate::test_support::HANG));
        while !call.is_finished() {
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(call.join().unwrap().unwrap(), Ok(Reply::Noted));
        let counts = |agents: &Entity<crate::agents_model::AgentsModel>, cx: &mut VisualTestContext| {
            agents.read_with(cx, |agents, _| agents.agents().counts())
        };
        assert_eq!(counts(&there, cx), (1, 0), "lit in its vault");
        assert_eq!(counts(&here, cx), (0, 0), "not in the vault shown, its task of the same name");
        let said = cx.update(|_, cx| agents_said(&here, cx));
        assert_eq!(said, (None, None), "the status bar counts the vault shown");
    }

    #[gpui::test]
    fn an_agent_s_change_to_a_setting_is_said_once_by_its_name_and_undone_from_the_status_bar(cx: &mut TestAppContext) {
        use crate::workspace::Note;
        use oyez_core::protocol::{Reply, Request, Sent};
        use oyez_core::space::PaneId;
        let vault = TempDir::vault(FILES);
        let kept = TempDir::new();
        let file = kept.0.join("settings.json");
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
            crate::prefs::know(oyez_core::settings::Boards::default(), Some(file.clone()), cx);
        });
        let dir = crate::test_support::SocketDir::new();
        let socket = crate::socket_server::AppSocket::start(&dir.socket()).unwrap();
        cx.update(|cx| crate::agents_model::serve(&socket, cx));
        let cx = open(cx, &vault);
        // Claude Code, in pane 0 of `two`, with its pane's secret.
        let two = TaskId::parse("two").unwrap();
        let agents = vault_agents(cx);
        agents.update(cx, |agents, cx| {
            agents.opened(&two, PaneId(0));
            let detail = oyez_core::agents::Detail { harness: Some("claude".into()), ..Default::default() };
            let now = std::time::SystemTime::now();
            agents.report_with(&two, PaneId(0), oyez_core::agents::Report::Working, detail, now, cx).unwrap();
        });
        let root = vault.0.canonicalize().unwrap();
        let origin = oyez_core::callers::Origin { vault: Some(root), task: Some(two), pane: Some(PaneId(0)) };
        let pass = socket.admit(origin);
        let secret = oyez_core::callers::Secret::parse(&pass.env().1);
        let path = dir.socket();
        let ask = |cx: &mut VisualTestContext, request: Request| {
            let (path, sent) = (path.clone(), Sent { vault: None, secret, request });
            let call = std::thread::spawn(move || oyez_core::socket::call(&path, &sent, crate::test_support::HANG));
            while !call.is_finished() {
                cx.run_until_parked();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            redraw(cx);
            call.join().unwrap().unwrap()
        };
        let set = || Request::Set { key: "boards.fold_tests".into(), value: "off".into() };
        assert_eq!(ask(cx, set()), Ok(Reply::Said { text: "turned off Fold tests".into() }), "the agent hears it");
        let Ok(Reply::Said { text: listed }) = ask(cx, Request::Settings) else { panic!("listed") };
        let listed = oyez_core::settable::from_json(&listed).unwrap();
        assert!(listed.iter().any(|entry| entry.key == "boards.fold_tests" && entry.value == "off"), "at once");
        assert!(listed.iter().any(|entry| entry.key == "keys.ClearPane"), "the shortcuts too");
        let said = |cx: &mut VisualTestContext| shown_workspace(cx).read_with(cx, |w, _| w.note().cloned());
        let note = Note::Set {
            said: "Claude Code turned off Fold tests".into(),
            key: "boards.fold_tests".into(),
            was: "on".into(),
        };
        assert_eq!(said(cx), Some(note.clone()), "by its name");
        assert!(bounds(cx, "setting-set").is_some() && bounds(cx, "setting-set-undo").is_some(), "in the status bar");
        let again = ask(cx, set());
        assert_eq!(again, Ok(Reply::Said { text: "boards.fold_tests is off already: nothing changed".into() }));
        assert_eq!(said(cx), Some(note), "said once");
        let undo = bounds(cx, "setting-set-undo").unwrap().center();
        cx.simulate_click(undo, Modifiers::default());
        redraw(cx);
        assert!(cx.update(|_, cx| crate::prefs::boards(cx)).fold_tests, "undone");
        assert!(bounds(cx, "setting-set").is_none(), "and no longer said");
        // Undo when what it had is another's since: said, and nothing changes.
        let split = Request::Set { key: "keys.SplitRight".into(), value: "cmd-shift-s".into() };
        assert!(matches!(ask(cx, split), Ok(Reply::Said { .. })));
        cx.update(|_, cx| crate::agent_settings::apply("keys.SplitDown", "cmd-d", cx)).unwrap();
        let undo = bounds(cx, "setting-set-undo").unwrap().center();
        cx.simulate_click(undo, Modifiers::default());
        redraw(cx);
        let Some(Note::Done { said, failed: Some(why) }) = said(cx) else { panic!("said why: {:?}", said(cx)) };
        assert_eq!(said, "keys.SplitRight not set back");
        assert!(why.contains("Split down"), "{why}");
        assert!(crate::keymap::chosen().contains(&(crate::keymap::Command::SplitRight, "cmd-shift-s".into())));
        crate::keymap::choose(Vec::new());
        drop(pass);
    }

    #[gpui::test]
    fn an_agent_runs_a_command_over_the_socket_and_waits_a_bounded_time(cx: &mut TestAppContext) {
        use oyez_core::protocol::{Reply, Request, Response};
        use oyez_core::space::PaneId;
        let vault = TempDir::vault(FILES);
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let dir = crate::test_support::SocketDir::new();
        let socket = crate::socket_server::AppSocket::start(&dir.socket()).unwrap();
        cx.update(|cx| crate::agents_model::serve(&socket, cx));
        let cx = open(cx, &vault);
        let path = dir.socket();
        let two = || TaskId::parse("two").unwrap();
        // The agent's pane's secret, as the space hands it to pane 0.
        let root = vault.0.canonicalize().unwrap();
        let origin = oyez_core::callers::Origin { vault: Some(root), task: Some(two()), pane: Some(PaneId(0)) };
        let pass = socket.admit(origin);
        let secret = oyez_core::callers::Secret::parse(&pass.env().1);
        // Each request on a thread, as `oyez mcp` makes it, the app's clock moving meanwhile.
        let ask_with = |secret: Option<oyez_core::callers::Secret>, request: Request| -> Response {
            let path = path.clone();
            let sent = oyez_core::protocol::Sent { vault: None, secret, request };
            let call = std::thread::spawn(move || {
                oyez_core::socket::call(&path, &sent, std::time::Duration::from_secs(70)).unwrap()
            });
            while !call.is_finished() {
                cx.executor().advance_clock(std::time::Duration::from_millis(100));
                cx.run_until_parked();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            call.join().unwrap()
        };
        let ask = |request: Request| ask_with(secret, request);
        let opened = ask(Request::OpenSpace { task: two() });
        // Its panes, each by its handle first.
        let first = |text: &str| text.split(' ').next().unwrap_or_default().to_string();
        assert!(
            matches!(&opened, Ok(Reply::Said { text }) if oyez_core::pane_handles::is_handle(&first(text))),
            "{opened:?}"
        );
        let run = || Request::Run {
            task: two(),
            caller: Some(PaneId(0)),
            pane: None,
            command: "sleep 30".into(),
            name: None,
            now: false,
        };
        // Claiming pane 0 from outside oyez: refused, nothing run.
        let outside = ask_with(None, run());
        assert_eq!(outside, Err(oyez_core::protocol::Refusal::failed(oyez_core::callers::outside())));
        let ran = ask(run());
        let Ok(Reply::Pane { pane, .. }) = ran else { panic!("{ran:?}") };
        // Waited a second, and answered by the app at its deadline: the agent's turn comes back.
        let waited =
            ask(Request::WaitForExit { task: two(), pane: oyez_core::protocol::PaneRef::Number(pane), seconds: 1 });
        assert!(matches!(&waited, Ok(Reply::Said { text }) if text.starts_with("still running")), "{waited:?}");
    }

    #[gpui::test]
    fn no_agent_connected_is_said_with_the_way_to_connect_until_one_is(cx: &mut TestAppContext) {
        use std::sync::atomic::{AtomicBool, Ordering};
        let vault = TempDir::vault(FILES);
        let opened = std::sync::Arc::new(AtomicBool::new(false));
        let heard = opened.clone();
        cx.update(|cx| {
            cx.on_action(move |_: &crate::settings_view::OpenSettings, _| heard.store(true, Ordering::SeqCst));
        });
        let cx = open(cx, &vault);
        assert!(bounds(cx, "agents-none").is_none(), "not known yet: nothing said");
        cx.update(|_, cx| crate::settings_view::know_connected(false, cx));
        redraw(cx);
        assert!(bounds(cx, "agents-none").is_some(), "none connected: said");
        let connect = bounds(cx, "agents-connect").expect("connect").center();
        cx.simulate_click(connect, Modifiers::default());
        redraw(cx);
        assert!(opened.load(Ordering::SeqCst), "connect: Settings");
        // An agent reporting is one connected: its counts instead.
        let agents = vault_agents(cx);
        report(&agents, cx, "one", 0, oyez_core::agents::Report::Working);
        assert!(bounds(cx, "agents-none").is_none() && bounds(cx, "agents-working").is_some());
        cx.update(|_, cx| crate::settings_view::know_connected(true, cx));
        redraw(cx);
        assert!(bounds(cx, "agents-none").is_none());
    }

    #[gpui::test]
    fn the_first_task_s_space_says_to_connect_an_agent_first(cx: &mut TestAppContext) {
        let brief = oyez_core::first_task::file("2026-12-12");
        let vault = TempDir::vault(&[("boards/tasks/set-up-oyez.md", brief.as_str()), FILES[0]]);
        let id = TaskId::parse(oyez_core::first_task::ID).unwrap();
        windows::save(&vault.0, &[Location::Space(id)]).unwrap();
        let cx = open(cx, &vault);
        cx.update(|_, cx| crate::settings_view::know_connected(false, cx));
        redraw(cx);
        assert!(bounds(cx, "agents-connect-first").is_some(), "its agent needs connecting before anything");
        assert!(bounds(cx, "agents-connect").is_some() && bounds(cx, "agents-none").is_none(), "with its link");
        // Anywhere else, as ever.
        shown_workspace(cx).update_in(cx, |w, window, cx| w.open_board("alpha", window, cx));
        redraw(cx);
        assert!(bounds(cx, "agents-none").is_some() && bounds(cx, "agents-connect-first").is_none());
    }

    #[gpui::test]
    fn the_question_mark_beside_settings_opens_send_feedback_and_the_docs(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        cx.update(|_, cx| crate::feedback::init(cx));
        let click = |cx: &mut VisualTestContext, selector: &'static str| {
            let at = bounds(cx, selector).unwrap_or_else(|| panic!("{selector}")).center();
            cx.simulate_click(at, Modifiers::default());
            redraw(cx);
        };
        let settings = bounds(cx, "settings").expect("settings");
        let help = bounds(cx, "help").expect("the ? in the sidebar's footer");
        assert!(help.left() > settings.right() && help.top() == settings.top(), "beside settings");
        assert!(bounds(cx, "help-menu").is_none(), "closed until asked");
        click(cx, "help");
        let menu = bounds(cx, "help-menu").expect("a click opens it");
        assert!(menu.bottom() <= help.top(), "above it");
        let sidebar = bounds(cx, "sidebar").unwrap();
        let inset = gpui::px(layout::HELP_MENU_INSET);
        assert_eq!((menu.left() - sidebar.left(), sidebar.right() - menu.right()), (inset, inset), "inset in it");
        cx.simulate_keystrokes("escape");
        redraw(cx);
        assert!(bounds(cx, "help-menu").is_none(), "escape closes it");
        click(cx, "help");
        click(cx, "help");
        assert!(bounds(cx, "help-menu").is_none(), "a click on it again closes it");
        click(cx, "help");
        cx.simulate_click(gpui::point(gpui::px(700.0), gpui::px(300.0)), Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "help-menu").is_none(), "a click anywhere else closes it");
        click(cx, "help");
        click(cx, "help-menu-docs");
        assert_eq!(cx.opened_url().as_deref(), Some(crate::chrome::DOCS), "the docs, in the browser");
        assert!(bounds(cx, "help-menu").is_none(), "a choice closes it");
        click(cx, "help");
        click(cx, "help-menu-feedback");
        cx.run_until_parked();
        let url = cx.opened_url().unwrap();
        assert!(url.starts_with(oyez_core::feedback::ISSUES), "a new issue: {url}");
    }

    #[gpui::test]
    fn the_plus_opens_its_menu_under_the_pointer_and_a_click_on_it_is_a_new_task(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let cx = open(cx, &vault);
        let away = gpui::point(gpui::px(700.0), gpui::px(500.0));
        let plus = bounds(cx, "new-task").expect("the title bar's +").center();
        cx.simulate_mouse_move(plus, None, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "new-menu").is_some(), "under the pointer, its menu");
        // Crossing to it keeps it, however long it takes there.
        let board = bounds(cx, "new-menu-board").expect("Board").center();
        cx.simulate_mouse_move(board, None, Modifiers::default());
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        redraw(cx);
        assert!(bounds(cx, "new-menu").is_some(), "kept while the pointer is on it");
        // Off both a moment, back within the grace: kept.
        cx.simulate_mouse_move(away, None, Modifiers::default());
        cx.executor().advance_clock(crate::theme::motion::NEW_MENU_GRACE / 2);
        cx.simulate_mouse_move(board, None, Modifiers::default());
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        redraw(cx);
        assert!(bounds(cx, "new-menu").is_some(), "back in time: kept");
        cx.simulate_click(board, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "new-board").is_some(), "Board: its sheet");
        assert!(bounds(cx, "new-menu").is_none(), "a choice closes it");
        cx.simulate_keystrokes("escape");
        redraw(cx);
        // Left, it closes a moment later.
        cx.simulate_mouse_move(plus, None, Modifiers::default());
        redraw(cx);
        cx.simulate_mouse_move(away, None, Modifiers::default());
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        redraw(cx);
        assert!(bounds(cx, "new-menu").is_none(), "gone once the pointer left");
        // A click on the + itself: a new task, as before.
        cx.simulate_click(plus, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "new-task-sheet").is_some(), "its sheet");
    }

    #[gpui::test]
    fn a_board_filtered_to_a_tag_says_it_and_how_many_of_its_tasks_with_save_and_clear(cx: &mut TestAppContext) {
        let mut files = FILES.to_vec();
        files.push(("boards/alpha/tagged.md", "---\nstatus: todo\ntags: [web]\n---\n# Tagged\n"));
        let vault = TempDir::vault(&files);
        let cx = open(cx, &vault);
        assert!(bounds(cx, "crumb-alpha").is_some() && bounds(cx, "crumb-view").is_none(), "no view, no filter");
        let tag = bounds(cx, "row-tag-tagged-0").unwrap().center();
        cx.simulate_click(tag, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "crumb-view").is_some(), "#web \u{25be}");
        assert!(bounds(cx, "crumb-count-1-of-2").is_some(), "1 of 2 tasks");
        assert!(bounds(cx, "crumb-save-view").is_some());
        let clear = bounds(cx, "crumb-clear").unwrap().center();
        cx.simulate_click(clear, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "crumb-view").is_none() && bounds(cx, "crumb-count-2").is_some(), "the whole board");
    }

    #[gpui::test]
    fn the_views_menu_opens_under_the_pointer_and_a_view_chosen_is_the_title(cx: &mut TestAppContext) {
        let mut files = FILES.to_vec();
        files.push(("views.yml", "views:\n  - name: mine\n    show: \"@nobody\"\n"));
        let vault = TempDir::vault(&files);
        let cx = open(cx, &vault);
        let shown = crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "crumb-view").is_some()
        });
        assert!(shown, "all tasks \u{25be}, once the board has views");
        let chevron = bounds(cx, "crumb-view").unwrap().center();
        cx.simulate_mouse_move(chevron, None, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "views-menu").is_some(), "open under the pointer");
        assert!(bounds(cx, "views-menu-Edit views.yml").is_some());
        let mine = bounds(cx, "views-menu-mine").unwrap().center();
        cx.simulate_mouse_move(mine, None, Modifiers::default());
        cx.simulate_click(mine, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "views-menu").is_none(), "a choice closes it");
        assert!(bounds(cx, "crumb-count-0-of-1").is_some(), "mine: none of its 1 task");
        assert!(bounds(cx, "crumb-save-view").is_none(), "a view is saved already");
    }

    #[gpui::test]
    fn save_as_view_is_a_name_field_in_the_title_and_escape_leaves_it(cx: &mut TestAppContext) {
        let mut files = FILES.to_vec();
        files.push(("boards/alpha/tagged.md", "---\nstatus: todo\ntags: [web]\n---\n# Tagged\n"));
        let vault = TempDir::vault(&files);
        let cx = open(cx, &vault);
        let tag = bounds(cx, "row-tag-tagged-0").unwrap().center();
        cx.simulate_click(tag, Modifiers::default());
        redraw(cx);
        let save = bounds(cx, "crumb-save-view").unwrap().center();
        cx.simulate_click(save, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "view-name").is_some() && bounds(cx, "view-every-board").is_some());
        assert!(bounds(cx, "crumb-save-view").is_none() && bounds(cx, "crumb-clear").is_none());
        let every = bounds(cx, "view-every-board").unwrap().center();
        cx.simulate_click(every, Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "view-name").is_some(), "the switch keeps the field");
        cx.simulate_input("web");
        cx.simulate_keystrokes("escape");
        redraw(cx);
        assert!(bounds(cx, "view-name").is_none() && bounds(cx, "crumb-save-view").is_some(), "left, the filter kept");
        assert!(!vault.0.join("views.yml").exists(), "nothing saved");
    }

    #[gpui::test]
    fn a_window_opens_on_the_board_it_last_showed(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        windows::save(&vault.0, &[Location::Board("beta".into())]).unwrap();
        let cx = open(cx, &vault);
        assert!(bounds(cx, "crumb-beta").is_some(), "the breadcrumb names it");
        assert!(bounds(cx, "crumb-count-2").is_some(), "with its tasks");
        assert!(bounds(cx, "sidebar-alpha").is_some() && bounds(cx, "sidebar-beta").is_some());
    }

    /// A window at its first run, offering `vault`; it remembers what it makes in `settings`.
    fn first_run(cx: &mut TestAppContext, vault: PathBuf, settings: PathBuf) -> &mut VisualTestContext {
        cx.executor().allow_parking();
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let (_, cx) =
            cx.add_window_view(move |window, cx| first_run_window(vault, Some(settings), None, None, window, cx));
        redraw(cx);
        cx
    }

    /// Redraws until `selector` is on screen (`test_support::until`).
    fn wait_for(cx: &mut VisualTestContext, selector: &'static str) -> bool {
        crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, selector).is_some()
        })
    }

    #[gpui::test]
    fn the_first_run_creates_a_vault_and_the_window_becomes_its_board(cx: &mut TestAppContext) {
        let dir = TempDir::new();
        let (vault, settings) = (dir.0.join("oyez"), dir.0.join("support/settings.json"));
        let cx = first_run(cx, vault.clone(), settings.clone());
        assert!(bounds(cx, "first-run").is_some() && bounds(cx, "sidebar").is_none());
        let create = bounds(cx, "create-vault").expect("Create empty");
        cx.simulate_click(create.center(), Modifiers::default());
        assert!(wait_for(cx, "crumb-tasks"), "{:?}", bounds(cx, "first-run-error"));
        assert!(oyez_core::vault::is_vault(&vault));
        assert!(!vault.join("boards/tasks/set-up-oyez.md").exists(), "empty: no first task");
        let remembered = oyez_core::settings::load(&settings).unwrap();
        assert_eq!(remembered.current(), Some(vault.as_path()), "this Mac remembers it");
    }

    #[gpui::test]
    fn setting_up_with_an_agent_opens_the_vault_on_its_first_task(cx: &mut TestAppContext) {
        let dir = TempDir::new();
        let (vault, settings) = (dir.0.join("oyez"), dir.0.join("support/settings.json"));
        let cx = first_run(cx, vault.clone(), settings.clone());
        assert!(bounds(cx, "set-up-vault").is_some(), "the main action, beside Create empty");
        // ⌘↵ anywhere but the remote's field: the main action.
        cx.simulate_keystrokes("cmd-enter");
        let id = TaskId::parse(oyez_core::first_task::ID).unwrap();
        let opened = crate::test_support::until(|| {
            redraw(cx);
            shown_workspace(cx).read_with(cx, |w, _| w.space(&id).is_some())
        });
        assert!(opened, "{:?}", bounds(cx, "first-run-error"));
        assert!(vault.join("boards/tasks/set-up-oyez.md").is_file(), "the brief, a task");
        redraw(cx);
        assert!(bounds(cx, "task-file").is_none(), "its shell alone: the task file closed at first");
        let here = shown_workspace(cx).read_with(cx, |w, _| w.current().clone());
        assert_eq!(here, Location::Space(id), "its space");
        let remembered = oyez_core::settings::load(&settings).unwrap();
        assert_eq!(remembered.current(), Some(vault.as_path()), "this Mac remembers it");
    }

    #[gpui::test]
    fn a_vault_made_where_one_was_shows_none_of_its_old_panes(cx: &mut TestAppContext) {
        let dir = TempDir::new();
        let (vault, home) = (dir.0.join("oyez"), dir.0.join("home"));
        let support = oyez_core::settings::support_dir(&home);
        let task = TaskId::parse(oyez_core::first_task::ID).unwrap();
        let kept = oyez_core::histories::dir(&support, &vault, &task);
        oyez_core::histories::keep(&kept, &[(0, b"a deleted vault's pane".to_vec())]).unwrap();
        cx.executor().allow_parking();
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let settings = dir.0.join("settings.json");
        let (_, cx) =
            cx.add_window_view(move |window, cx| first_run_window(vault, Some(settings), Some(home), None, window, cx));
        redraw(cx);
        cx.simulate_keystrokes("cmd-enter");
        let gone = crate::test_support::until(|| {
            redraw(cx);
            oyez_core::histories::load(&kept).is_empty() && bounds(cx, "first-run").is_none()
        });
        assert!(gone, "made anew: its panes start with nothing of the old vault's");
    }

    #[gpui::test]
    fn the_first_run_lays_out_at_the_mockup_s_measures(cx: &mut TestAppContext) {
        let dir = TempDir::new();
        let cx = first_run(cx, dir.0.join("oyez"), dir.0.join("settings.json"));
        let title = bounds(cx, "first-run-title").unwrap();
        let (top, side, _) = layout::FIRST_RUN_PAD;
        assert_eq!(title.origin, gpui::point(gpui::px(side), gpui::px(layout::TITLE_BAR_HEIGHT + top)));
        let field = bounds(cx, "vault-field").unwrap();
        assert_eq!((field.origin.x, field.size.width), (gpui::px(96.0), gpui::px(760.0 - 2.0 * 96.0)));
        assert_eq!(field.size.height, gpui::px(layout::FIELD_HEIGHT));
    }

    #[gpui::test]
    fn a_folder_already_in_use_is_refused_and_said(cx: &mut TestAppContext) {
        let dir = TempDir::new();
        dir.write("code/Cargo.toml", "");
        let cx = first_run(cx, dir.0.join("code"), dir.0.join("settings.json"));
        let create = bounds(cx, "create-vault").expect("Create");
        cx.simulate_click(create.center(), Modifiers::default());
        assert!(wait_for(cx, "first-run-error"));
        assert!(!dir.0.join("code/boards").exists() && !dir.0.join("settings.json").exists());
        assert!(bounds(cx, "first-run").is_some(), "still asking");
    }

    #[gpui::test]
    fn command_enter_in_the_remote_s_field_clones_rather_than_creates(cx: &mut TestAppContext) {
        let dir = TempDir::new();
        let cx = first_run(cx, dir.0.join("oyez"), dir.0.join("settings.json"));
        let remote = bounds(cx, "remote-field").expect("the remote's field");
        cx.simulate_click(remote.center(), Modifiers::default());
        cx.simulate_keystrokes("cmd-enter");
        assert!(wait_for(cx, "first-run-error"), "no remote to clone");
        assert!(!dir.0.join("oyez").exists(), "no vault made");
    }

    #[gpui::test]
    fn joining_a_team_clones_its_vault_where_the_vault_field_says(cx: &mut TestAppContext) {
        let dir = TempDir::new();
        let team = dir.0.join("team");
        oyez_core::ops::create_vault(&team, "core").unwrap();
        for args in [&["add", "."][..], &["commit", "-q", "-m", "first"]] {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(&team)
                .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
                .args(args)
                .run();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        }
        let mine = dir.0.join("mine");
        let cx = first_run(cx, mine.clone(), dir.0.join("settings.json"));
        let remote = bounds(cx, "remote-field").expect("the remote's field");
        cx.simulate_click(remote.center(), Modifiers::default());
        cx.simulate_input(&team.to_string_lossy());
        let clone = bounds(cx, "clone-vault").expect("Clone");
        cx.simulate_click(clone.center(), Modifiers::default());
        assert!(wait_for(cx, "crumb-core"), "{:?}", bounds(cx, "first-run-error"));
        assert!(oyez_core::vault::is_vault(&mine));
    }

    #[gpui::test]
    fn choose_asks_where_and_fills_the_field(cx: &mut TestAppContext) {
        let dir = TempDir::new();
        let cx = first_run(cx, dir.0.join("oyez"), dir.0.join("settings.json"));
        let choose = bounds(cx, "choose-vault").expect("choose…");
        cx.simulate_click(choose.center(), Modifiers::default());
        redraw(cx);
        assert!(cx.did_prompt_for_new_path());
        let chosen = dir.0.join("elsewhere/Vault");
        cx.simulate_new_path_selection(|_| Some(chosen.clone()));
        redraw(cx);
        cx.simulate_keystrokes("cmd-enter");
        assert!(wait_for(cx, "crumb-tasks"));
        assert!(oyez_core::vault::is_vault(&chosen));
    }

    #[gpui::test]
    fn the_title_bar_s_plus_opens_the_sheet_over_the_whole_window(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let cx = open(cx, &vault);
        let row = bounds(cx, "row-one").expect("a task");
        let plus = bounds(cx, "new-task").expect("the title bar's +");
        cx.simulate_click(plus.center(), Modifiers::default());
        redraw(cx);
        let sheet = bounds(cx, "new-task-sheet").expect("the sheet");
        let backdrop = bounds(cx, "new-task-backdrop").unwrap();
        let viewport = cx.update(|window, _| window.viewport_size());
        assert_eq!(
            (backdrop.origin, backdrop.size),
            (gpui::point(gpui::px(0.0), gpui::px(0.0)), viewport),
            "all of it"
        );
        assert_eq!(sheet.top(), gpui::px(layout::SHEET_TOP));
        assert_eq!(sheet.size.width, gpui::px(layout::SHEET_WIDTH));
        assert_eq!(sheet.center().x, viewport.width / 2.0, "centred");
        cx.simulate_click(row.center(), Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "task-file").is_none(), "nothing under the sheet reacts");
        cx.simulate_keystrokes("escape");
        redraw(cx);
        assert!(bounds(cx, "new-task-sheet").is_none());
    }

    #[gpui::test]
    fn a_mouse_s_back_and_forward_buttons_go_back_and_forward_anywhere_in_the_window(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        let row = bounds(cx, "row-one").expect("a task");
        cx.simulate_click(row.center(), Modifiers::default());
        assert!(wait_for(cx, "task-file"), "in its space");
        let sidebar = bounds(cx, "sidebar").unwrap().center();
        let press = |cx: &mut VisualTestContext, direction| {
            cx.simulate_mouse_down(sidebar, gpui::MouseButton::Navigate(direction), Modifiers::default());
            cx.simulate_mouse_up(sidebar, gpui::MouseButton::Navigate(direction), Modifiers::default());
            redraw(cx);
        };
        press(cx, gpui::NavigationDirection::Back);
        assert!(bounds(cx, "task-file").is_none() && bounds(cx, "row-one").is_some(), "back on the board");
        press(cx, gpui::NavigationDirection::Forward);
        assert!(bounds(cx, "task-file").is_some(), "forward in the space");
    }

    #[gpui::test]
    fn in_a_space_the_title_bar_toggles_its_task_file(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        assert!(bounds(cx, "toggle-task-file").is_none(), "on a board: no task file to toggle");
        let row = bounds(cx, "row-one").expect("a task");
        cx.simulate_click(row.center(), Modifiers::default());
        crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "task-file").is_some()
        });
        assert!(bounds(cx, "task-file").is_some(), "the space opens with its task file");
        let toggle = bounds(cx, "toggle-task-file").expect("the toggle, in a space");
        let title_bar = bounds(cx, "title-bar").unwrap();
        assert_eq!(toggle.right(), title_bar.right() - gpui::px(layout::TITLE_BAR_PAD_RIGHT), "at the top right");
        cx.simulate_click(toggle.center(), Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "task-file").is_none(), "closed");
        cx.simulate_click(toggle.center(), Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "task-file").is_some(), "back");
    }

    #[gpui::test]
    fn a_repo_not_on_this_mac_is_said_with_what_to_do(cx: &mut TestAppContext) {
        let vault = TempDir::vault(&[(
            "boards/alpha/one.md",
            "---\nstatus: todo\nrepos: [github.com/org/nowhere-at-all]\n---\n# One\n",
        )]);
        let cx = open(cx, &vault);
        let row = bounds(cx, "row-one").expect("a task");
        cx.simulate_click(row.center(), Modifiers::default());
        crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "missing-github.com/org/nowhere-at-all").is_some()
        });
        assert!(in_a_notice(cx, "missing-github.com/org/nowhere-at-all"), "said in a notice");
        assert!(bounds(cx, "missing-github.com/org/nowhere-at-all-link-a-folder").is_some(), "link a folder");
        assert!(bounds(cx, "missing-github.com/org/nowhere-at-all-clone").is_some(), "clone");
    }

    #[gpui::test]
    fn a_file_of_the_vault_with_a_mistake_is_said_with_open(cx: &mut TestAppContext) {
        let vault = TempDir::vault(&[
            ("boards/alpha/board.yml", "columns: [todo, done]\nhooks: [nope]\n"),
            ("boards/alpha/one.md", "---\nstatus: todo\n---\n# One\n"),
        ]);
        let cx = open(cx, &vault);
        assert!(in_a_notice(cx, "vault-problems"), "said in a notice");
        let open_it = bounds(cx, "vault-problems-open").expect("open, beside it");
        cx.simulate_click(open_it.center(), Modifiers::default());
        redraw(cx);
        let workspace = shown_workspace(cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.current().clone()), Location::BoardFile("alpha".into()));
    }

    #[gpui::test]
    fn what_stands_in_a_task_s_folder_s_way_is_said_with_try_again(cx: &mut TestAppContext) {
        let vault = TempDir::vault(&[("boards/alpha/one.md", "---\nstatus: todo\nrepos: [nonsense]\n---\n# One\n")]);
        let cx = open(cx, &vault);
        let row = bounds(cx, "row-one").expect("a task");
        cx.simulate_click(row.center(), Modifiers::default());
        crate::test_support::until(|| {
            redraw(cx);
            bounds(cx, "folder-trouble-0").is_some()
        });
        assert!(in_a_notice(cx, "folder-trouble-0"), "said in a notice");
        let again = bounds(cx, "folder-trouble-0-try-again").expect("what to do, under it");
        assert!(bounds(cx, "folder-trouble-0-copy-output").is_none(), "no tool printed anything");
        cx.simulate_click(again.center(), Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "folder-trouble-0").is_some(), "made again, and still in the way: said again");
    }

    /// Presses on `row`, drags it onto `onto`, and lets go there.
    fn drag(cx: &mut VisualTestContext, row: &'static str, onto: &'static str) {
        let (from, to) = (bounds(cx, row).unwrap().center(), bounds(cx, onto).unwrap().center());
        cx.simulate_mouse_down(from, gpui::MouseButton::Left, Modifiers::default());
        for step in 1..=4 {
            let at = from + (to - from) * (step as f32 / 4.);
            cx.simulate_mouse_move(at, gpui::MouseButton::Left, Modifiers::default());
            redraw(cx);
        }
        cx.simulate_mouse_up(to, gpui::MouseButton::Left, Modifiers::default());
        redraw(cx);
    }

    #[gpui::test]
    fn a_task_dropped_on_a_board_in_the_sidebar_goes_there(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        // On its own board: nowhere to go.
        drag(cx, "row-one", "sidebar-alpha");
        assert!(vault.0.join("boards/alpha/one.md").is_file());
        drag(cx, "row-one", "sidebar-beta");
        let moved = crate::test_support::until(|| {
            redraw(cx);
            vault.0.join("boards/beta/one.md").is_file()
        });
        assert!(moved && !vault.0.join("boards/alpha/one.md").exists());
        assert!(bounds(cx, "crumb-alpha").is_some(), "you stay where you were");
        assert!(bounds(cx, "row-one").is_none(), "gone from it");
    }

    /// Presses on board `from`'s row in the sidebar and drags it into the top quarter of board
    /// `to`'s; lets go there, unless `escape` first.
    fn drag_board(cx: &mut VisualTestContext, from: &str, to: &str, escape: bool) {
        use gpui::MouseButton;
        let row = |cx: &mut VisualTestContext, name: &str| {
            let selector: &'static str = Box::leak(format!("sidebar-{name}").into_boxed_str());
            bounds(cx, selector).expect("its row")
        };
        let start = row(cx, from).center();
        let over = row(cx, to);
        let end = gpui::point(over.center().x, over.top() + over.size.height / 4.0);
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        for step in 1..=4 {
            let at = start + (end - start) * (step as f32 / 4.0);
            cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
            redraw(cx);
        }
        assert!(cx.update(|_, cx| cx.has_active_drag()), "dragging");
        assert!(bounds(cx, "board-veil").is_some(), "its row veiled where it was");
        assert!(bounds(cx, "board-landing").is_some(), "the blue hairline where it lands");
        if escape {
            cx.simulate_keystrokes("escape");
            redraw(cx);
            assert!(!cx.update(|_, cx| cx.has_active_drag()), "Escape let go of it");
        }
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        redraw(cx);
    }

    /// The boards `names` as the sidebar shows them, top to bottom.
    fn sidebar_order(cx: &mut VisualTestContext, names: &[&'static str]) -> Vec<&'static str> {
        let mut shown: Vec<(Pixels, &'static str)> = names
            .iter()
            .map(|name| {
                let selector: &'static str = Box::leak(format!("sidebar-{name}").into_boxed_str());
                (bounds(cx, selector).expect("in the sidebar").top(), *name)
            })
            .collect();
        shown.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        shown.into_iter().map(|(_, name)| name).collect()
    }

    const GAMMA: (&str, &str) = ("boards/gamma/board.yml", "columns: [todo, done]\n");

    /// A window on a vault of three boards, alpha, beta and gamma, its keys bound.
    fn three_boards(cx: &mut TestAppContext) -> (TempDir, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_base::init(cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        let vault = TempDir::vault(&[FILES, &[GAMMA]].concat());
        let cx = open(cx, &vault);
        (vault, cx)
    }

    #[gpui::test]
    fn a_board_dragged_to_the_top_of_the_sidebar_is_cmd_1(cx: &mut TestAppContext) {
        let (vault, cx) = three_boards(cx);
        let boards = ["alpha", "beta", "gamma"];
        drag_board(cx, "gamma", "alpha", false);
        assert_eq!(sidebar_order(cx, &boards), ["gamma", "alpha", "beta"], "in the frame it is let go");
        assert!(bounds(cx, "board-veil").is_none() && bounds(cx, "board-landing").is_none(), "the drag is over");
        assert!(bounds(cx, "crumb-alpha").is_some(), "a drag is not a click: you stay where you were");
        let written = crate::test_support::until(|| {
            redraw(cx);
            oyez_core::boards_order::load(&vault.0).unwrap() == ["gamma", "alpha", "beta"]
        });
        assert!(written, "this Mac's order");
        cx.simulate_keystrokes("cmd-1");
        redraw(cx);
        assert!(bounds(cx, "crumb-gamma").is_some(), "⌘1 opens it");
        cx.simulate_keystrokes("cmd-3");
        redraw(cx);
        assert!(bounds(cx, "crumb-beta").is_some(), "and each key follows its place");
    }

    #[gpui::test]
    fn a_board_that_appears_during_a_drag_is_never_moved_in_its_place(cx: &mut TestAppContext) {
        use gpui::MouseButton;
        let (_vault, cx) = three_boards(cx);
        let (start, alpha) = (bounds(cx, "sidebar-gamma").unwrap().center(), bounds(cx, "sidebar-alpha").unwrap());
        let end = gpui::point(alpha.center().x, alpha.top() + alpha.size.height / 4.0);
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(start - gpui::point(px(0.), px(8.)), MouseButton::Left, Modifiers::default());
        redraw(cx);
        // A pull brings `aa` while gamma is in the hand: it comes first, and gamma's place is beta's.
        let model = cx.update(|_, cx| cx.global::<crate::vaults::Vaults>().all()[0].model.clone());
        let contents = "columns: [todo, done]\n".to_string();
        let pulled = oyez_core::vault::Change::Written { path: "boards/aa/board.yml".into(), contents, modified: None };
        model.update(cx, |model, cx| model.changed(vec![pulled], cx));
        redraw(cx);
        assert!(bounds(cx, "sidebar-aa").is_some(), "the new board shows");
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        redraw(cx);
        let (veil, gamma) = (bounds(cx, "board-veil").expect("veiled"), bounds(cx, "sidebar-gamma").unwrap());
        assert!(gamma.contains(&veil.center()), "the veil stays on the board picked up");
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        redraw(cx);
        let shown = sidebar_order(cx, &["alpha", "aa", "beta", "gamma"]);
        assert_eq!(shown, ["gamma", "aa", "alpha", "beta"], "the board picked up, not the one now in its place");
    }

    #[gpui::test]
    fn a_board_let_go_with_escape_stays_where_it_was(cx: &mut TestAppContext) {
        let (vault, cx) = three_boards(cx);
        drag_board(cx, "gamma", "alpha", true);
        assert_eq!(sidebar_order(cx, &["alpha", "beta", "gamma"]), ["alpha", "beta", "gamma"]);
        assert!(bounds(cx, "board-veil").is_none(), "no longer veiled");
        cx.run_until_parked();
        assert!(!vault.0.join(".oyez/boards-order.json").exists(), "nothing written");
    }

    #[gpui::test]
    fn a_board_in_the_sidebar_opens_on_a_click(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let cx = open(cx, &vault);
        assert!(bounds(cx, "crumb-alpha").is_some(), "nothing saved: the first board");
        let beta = bounds(cx, "sidebar-beta").expect("beta in the sidebar");
        cx.simulate_click(beta.center(), Modifiers::default());
        redraw(cx);
        assert!(bounds(cx, "crumb-beta").is_some());
    }
}
