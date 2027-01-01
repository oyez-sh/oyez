//! A board on screen (decisions.md §6 Board, `mockups/oyez-board.html`): its columns side by
//! side, each a list that only lays out the rows in view. The columns come from
//! `oyez_core::board_view`, rebuilt when the board's files change, once a minute for the ages
//! and once a second while a hook runs on a card; nothing is read from disk here.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::time::SystemTime;

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, DispatchPhase, Entity, EventEmitter, FocusHandle, Focusable,
    HitboxBehavior, Hsla, InteractiveElement, IntoElement, ListAlignment, ListOffset, ListState, OngoingScroll,
    ParentElement, Pixels, Render, Rgba, ScrollEvent, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    StyledText, Subscription, Task, WeakEntity, Window, actions, canvas, div, list, prelude::FluentBuilder, px,
    relative,
};
use gpui_base::input::{Input, InputEvent, InputState};
use oyez_core::agents::Lit;
use oyez_core::board::ColumnState;
use oyez_core::board_view::{self, ColumnView, Offered, RowState, RowView, Side};
use oyez_core::card;
use oyez_core::selection::{self, Arrow};
use oyez_core::tags::{Filter, Person};
use oyez_core::task::TaskId;
use oyez_core::vault::NO_STATUS;
use oyez_core::views_file::View;

use crate::avatars::Avatar;
use crate::dot::{DotState, dot};
use crate::keymap::{self, Command};
use crate::menu;
use crate::tags_field::{Entered, TagsField};
use crate::theme::{colour, layout, motion, text};
use crate::vault_model::{ChecksChanged, VaultChanged, VaultModel, ViewsChanged};

actions!(
    board,
    [
        MoveTaskLeft,
        MoveTaskRight,
        SelectUp,
        SelectDown,
        SelectLeft,
        SelectRight,
        SelectTop,
        SelectBottom,
        SelectFirstColumn,
        SelectLastColumn,
        OpenSelected,
        DeleteSelected,
        Deselect,
        View1,
        View2,
        View3,
        View4,
        View5,
        View6,
        View7,
        View8,
        View9,
        AllTasks
    ]
);

pub struct BoardView {
    model: Entity<VaultModel>,
    /// The board shown, by name; `None` when the vault has no board.
    board: Option<String>,
    columns: Vec<Rc<ColumnView>>,
    /// One per column: what it has laid out and where it is scrolled.
    lists: Vec<ListState>,
    /// Where the board is scrolled sideways, kept while you are in a task.
    scroll: ScrollHandle,
    /// The trackpad gesture under way: the axis it started on, which it keeps.
    swipe: Rc<RefCell<OngoingScroll>>,
    focus: FocusHandle,
    /// The row under the pointer: what ⌥← and ⌥→ move.
    hovered: Option<TaskId>,
    /// The task a key just moved: the keys keep moving it, wherever its row went, until the
    /// pointer moves (else a second ⌥→ would move whatever slid under the pointer).
    held: Option<TaskId>,
    /// The selected task: what the arrows move, ↵ opens, ⌘⌫ deletes (`docs/plans/task-menu.md`).
    selected: Option<TaskId>,
    /// The selected task's menu, open where it was right-clicked.
    menu: Option<TaskMenu>,
    /// A task's tags as a field, where its menu was (Tags…).
    tagging: Option<Tagging>,
    /// The column whose menu is open, by index (`oyez-board-column-menu`).
    column_menu: Option<usize>,
    /// The column menu's choices shown beside it: its layouts (Layout for tasks here ▸) or its
    /// states (State ▸).
    column_submenu: Option<ColumnSubmenu>,
    /// The column whose name is a field (Rename…), by index.
    renaming: Option<(usize, Entity<InputState>, Subscription)>,
    /// A rename asked and not yet in the files: its header says the new name meanwhile.
    renamed: Option<(String, String)>,
    /// The finished columns shown whole (`27 more` clicked), by index, until another board is shown.
    whole: BTreeSet<usize>,
    /// What the board is filtered to (`oyez-board-tag`, `oyez-board-filter-menu`): a view's, or
    /// ticked in Filter ▸ and not saved, then the window's alone until cleared or another board
    /// is shown. Naming nothing, every task.
    filter: Filter,
    /// The view shown, by name, when `filter` is its (`oyez-board-view`).
    view: Option<String>,
    /// The title's views menu (`oyez-board-views-menu`): open while the pointer is on its `▾` or
    /// on it, its Filter ▸ shown or not.
    views_menu: ViewsMenu,
    /// Filter ▸ open where the board's ground was right-clicked.
    filtering: Option<gpui::Point<Pixels>>,
    /// `save as view…` clicked: the name field in its place (`oyez-new-view`).
    saving: Option<Saving>,
    /// How many tasks the board has, the filter aside.
    all: usize,
    /// The task last opened from this board, which the first arrow selects.
    last_opened: Option<TaskId>,
    /// Each row's middle, as last drawn: an arrow to the side lands nearest the same height.
    heights: Rc<RefCell<HashMap<TaskId, f32>>>,
    /// Tasks whose pane rang while their space was out of view.
    rang: BTreeSet<TaskId>,
    /// What the board says in its first column while it has no task (`board_view::empty`).
    empty: Option<board_view::Empty>,
    /// The task being dragged, while it is.
    dragging: Option<DraggedTask>,
    /// Where the pointer drags it.
    drag_at: Option<gpui::Point<Pixels>>,
    /// The last frame a card held near the board's edge scrolled it, while it does.
    edge_frame: Option<std::time::Instant>,
    /// Each column's place as last painted: a dragged row's copy keeps its width, its menu sits
    /// under its `···`.
    placed: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    /// Where the pointer was last seen, to tell a real move from a row moving under it.
    pointer: Option<gpui::Point<gpui::Pixels>>,
    _changed: Subscription,
    /// Its tasks' checks changed: its cards say them.
    _checked: Subscription,
    _views: Subscription,
    /// The agents' states, which light the rows' dots.
    _agents: Option<Subscription>,
    _code: Option<Subscription>,
    _ages: Task<()>,
    /// A hook runs on one of its cards: drawn again each second, its time said (`push 3s`).
    ticking: bool,
    /// Cards' tips under the pointer: a rest shows one, and the next at once after it, as a
    /// shortcut's hint (`hints`).
    tips: crate::hints::Hints,
    _tip_due: Option<Task<()>>,
    /// Whether cards say their ids (Settings › Boards), as last laid out.
    ids: bool,
    _prefs: Subscription,
}

impl BoardView {
    /// Shows `board`, or the first board when it is `None` or gone.
    pub fn new(model: Entity<VaultModel>, board: Option<String>, cx: &mut Context<Self>) -> BoardView {
        let changed = cx.subscribe(&model, |view: &mut BoardView, _, changed: &VaultChanged, cx| {
            // Another board's change leaves this one alone.
            if changed.0.is_none() || changed.0 == view.board {
                view.refresh(cx);
            }
        });
        let checked = cx.subscribe(&model, |view: &mut BoardView, _, changed: &ChecksChanged, cx| {
            if changed.0.is_none() || changed.0 == view.board {
                view.refresh(cx);
            }
        });
        // `views.yml` read again, a view saved, the board's view read at launch, you found.
        let views = cx.subscribe(&model, |view: &mut BoardView, _, _: &ViewsChanged, cx| {
            let board = view.board.clone();
            view.follow_views(board.as_deref(), cx);
            view.refresh(cx);
        });
        let agents = model.read(cx).agents().clone();
        let agents = Some(cx.observe(&agents, |view, _, cx| view.refresh(cx)));
        // A task's code changing (a commit, an edit in its worktree) says itself on its card.
        let code = crate::vaults::code(model.read(cx).root(), cx);
        let code = code.map(|code| cx.observe(&code, |view, _, cx| view.refresh(cx)));
        let ages = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(motion::AGES).await;
                if this.update(cx, |view, cx| view.refresh(cx)).is_err() {
                    return;
                }
            }
        });
        let mut view = BoardView {
            model,
            board,
            columns: Vec::new(),
            lists: Vec::new(),
            scroll: ScrollHandle::new(),
            swipe: Rc::default(),
            focus: cx.focus_handle(),
            hovered: None,
            held: None,
            selected: None,
            menu: None,
            tagging: None,
            column_menu: None,
            column_submenu: None,
            renaming: None,
            renamed: None,
            whole: BTreeSet::new(),
            filter: Filter::default(),
            view: None,
            views_menu: ViewsMenu::default(),
            filtering: None,
            saving: None,
            all: 0,
            last_opened: None,
            heights: Rc::default(),
            dragging: None,
            drag_at: None,
            edge_frame: None,
            rang: BTreeSet::new(),
            empty: None,
            placed: Rc::default(),
            pointer: None,
            _changed: changed,
            _checked: checked,
            _views: views,
            _agents: agents,
            _code: code,
            _ages: ages,
            ticking: false,
            tips: Default::default(),
            _tip_due: None,
            ids: crate::prefs::boards(cx).show_ids,
            _prefs: crate::prefs::observe(cx),
        };
        view.refresh(cx);
        view
    }

    /// The board shown.
    pub fn board(&self) -> Option<&str> {
        self.board.as_deref()
    }

    /// Marks the tasks whose pane rang while their space was out of view (`bell` on their row).
    pub fn set_rang(&mut self, rang: BTreeSet<TaskId>, cx: &mut Context<Self>) {
        if rang != self.rang {
            self.rang = rang;
            self.refresh(cx);
        }
    }

    /// The columns shown, for tests.
    #[cfg(test)]
    pub fn columns(&self) -> &[Rc<ColumnView>] {
        &self.columns
    }

    /// How many tasks the board shown has, filtered.
    pub fn task_count(&self) -> usize {
        self.columns.iter().map(|column| column.rows.len()).sum()
    }

    /// How many it has, the filter aside.
    pub fn all_tasks(&self) -> usize {
        self.all
    }

    /// What it is filtered to; naming nothing, every task.
    pub fn filter(&self) -> &Filter {
        &self.filter
    }

    /// The view it shows, by name.
    pub fn view(&self) -> Option<&str> {
        self.view.as_deref()
    }

    /// The views on the board shown, in `views.yml`'s order.
    pub fn views_here(&self, cx: &gpui::App) -> Vec<View> {
        let Some(board) = self.board.as_deref() else { return Vec::new() };
        self.model.read(cx).views().on(board).cloned().collect()
    }

    /// Whether the board shown has views: its title says what it shows once it has.
    pub fn has_views(&self, cx: &gpui::App) -> bool {
        self.board.as_deref().is_some_and(|board| self.model.read(cx).views().on(board).next().is_some())
    }

    /// The view named `name` on the board shown, in any case.
    fn view_named(&self, name: &str, cx: &gpui::App) -> Option<View> {
        self.views_here(cx).into_iter().find(|view| oyez_core::tags::same(&view.name, name))
    }

    /// A click on a card's tag filters the board to it alone; none shows it whole.
    pub fn show_tag(&mut self, tag: Option<String>, cx: &mut Context<Self>) {
        let filter = tag.map(|tag| Filter { tags: vec![tag], people: Vec::new() }).unwrap_or_default();
        self.set_filter(None, filter, cx);
    }

    /// The board in the view `name`, as `views.yml` says it, or all tasks with none (or none of
    /// that name here): kept as the board's view, for the next time it is shown.
    pub fn choose_view(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        let view = name.and_then(|name| self.view_named(&name, cx));
        let filter = view.as_ref().map(|view| Filter::read(&view.show)).unwrap_or_default();
        self.set_filter(view.map(|view| view.name), filter, cx);
    }

    /// ⌃1 to ⌃9: the board's view at `index`, in `views.yml`'s order; ⌃0 (none), all tasks.
    pub fn choose_nth_view(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        match index {
            None => self.choose_view(None, cx),
            Some(index) => {
                if let Some(view) = self.views_here(cx).into_iter().nth(index) {
                    self.choose_view(Some(view.name), cx);
                }
            }
        }
    }

    /// A tick in Filter ▸: the person or tag named, or no longer; the filter is no view's now.
    pub fn tick(&mut self, offered: &Offered, cx: &mut Context<Self>) {
        let mut filter = self.filter.clone();
        match offered {
            Offered::Person(person) => filter.tick_person(person.clone()),
            Offered::Tag(tag) => filter.tick_tag(tag),
        }
        self.set_filter(None, filter, cx);
    }

    /// The board shown through `filter`, the view `view`'s or none: the board's view kept.
    fn set_filter(&mut self, view: Option<String>, filter: Filter, cx: &mut Context<Self>) {
        if let Some(board) = self.board.clone() {
            self.model.update(cx, |model, cx| model.choose_view(&board, view.as_deref(), cx));
        }
        self.view = view;
        self.filter = filter;
        self.saving = None;
        self.find_me(cx);
        self.refresh(cx);
    }

    /// Who `@me` is, looked for once a filter names you.
    fn find_me(&mut self, cx: &mut Context<Self>) {
        if self.filter.has_person(&Person::Me) {
            self.model.update(cx, |model, cx| model.find_me(cx));
        }
    }

    /// The view shown follows `views.yml` (its `show:` edited, it renamed or gone: all tasks),
    /// and a board just shown is in the view it was last in.
    fn follow_views(&mut self, board: Option<&str>, cx: &mut Context<Self>) {
        let Some(board) = board else { return };
        let model = self.model.read(cx);
        let chosen = || self.filter.is_empty().then(|| model.chosen_view(board).map(String::from)).flatten();
        let Some(name) = self.view.clone().or_else(chosen) else { return };
        let view = model.views().on(board).find(|view| oyez_core::tags::same(&view.name, &name)).cloned();
        match view {
            Some(view) => {
                self.filter = Filter::read(&view.show);
                self.view = Some(view.name);
            }
            None if self.view.is_some() => {
                self.view = None;
                self.filter = Filter::default();
            }
            None => {}
        }
        self.find_me(cx);
    }

    /// Shows `board`, if the vault has it.
    pub fn open(&mut self, board: &str, cx: &mut Context<Self>) {
        if self.board.as_deref() != Some(board) && self.model.read(cx).vault().board(board).is_some() {
            self.board = Some(board.to_string());
            (self.view, self.filter, self.saving) = (None, Filter::default(), None);
            self.follow_views(Some(board), cx);
            self.lists.clear();
            self.scroll.set_offset(gpui::Point::default());
            self.refresh(cx);
        }
    }

    /// The board's tasks, column by column.
    fn ids(&self) -> Vec<Vec<TaskId>> {
        self.columns.iter().map(|column| column.rows.iter().map(|row| row.id.clone()).collect()).collect()
    }

    /// An arrow: the selection moves that way, one task, or with ⌘ all the way (`all`). With
    /// none, the first arrow selects the task last opened, else the row under the pointer, else
    /// the first; with ⌘, it goes all the way from there. The row is scrolled into view.
    fn select_toward(&mut self, arrow: Arrow, all: bool, cx: &mut Context<Self>) {
        let ids = self.ids();
        let heights = self.heights.borrow();
        let height_of = |task: &TaskId| heights.get(task).copied();
        let next = match (&self.selected, all) {
            (None, false) => selection::first(&ids, self.last_opened.as_ref(), self.hovered.as_ref()),
            (None, true) => selection::first(&ids, self.last_opened.as_ref(), self.hovered.as_ref())
                .map(|start| selection::jump(&ids, &start, arrow, height_of).unwrap_or(start)),
            (Some(from), false) => selection::step(&ids, from, arrow, height_of),
            (Some(from), true) => selection::jump(&ids, from, arrow, height_of),
        };
        drop(heights);
        let Some(next) = next else { return };
        let place =
            ids.iter().enumerate().find_map(|(column, tasks)| Some((column, tasks.iter().position(|t| *t == next)?)));
        if let Some((column, index)) = place
            && let Some(list) = self.lists.get(column)
        {
            list.scroll_to_reveal_item(index);
            self.reveal_column(column);
        }
        self.selected = Some(next);
        cx.notify();
    }

    /// Shows the column `task` is in, as its file says: a task just made lands in view.
    pub fn reveal_task(&mut self, task: &TaskId, cx: &mut Context<Self>) {
        let vault = self.model.read(cx).vault();
        let status = vault.find(task).ok().map(|(_, task)| task.status.clone().unwrap_or_else(|| NO_STATUS.into()));
        if let Some(index) = status.and_then(|status| self.columns.iter().position(|column| column.name == status)) {
            self.reveal_column(index);
            cx.notify();
        }
    }

    /// Scrolls the board sideways, the least it can, to show column `index` whole, its selected
    /// ring included.
    fn reveal_column(&self, index: usize) {
        let Some(column) = self.placed.borrow().get(index).copied() else { return };
        let (offset, shown) = (self.scroll.offset(), self.scroll.bounds());
        let ring = px(layout::ROW_RING_REACH);
        let column = (column.left() - ring, column.right() + ring);
        nudge(&self.scroll, revealed(offset.x, (shown.left(), shown.right()), column) - offset.x);
    }

    /// A card held near the board's left or right edge scrolls it that way, a step a frame, until
    /// it is let go, moved away, or the board goes no further.
    fn edge_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (shown, last, now) = (self.scroll.bounds(), self.edge_frame.take(), cx.background_executor().now());
        let at = self.drag_at.filter(|at| self.dragging.is_some() && (shown.top()..shown.bottom()).contains(&at.y));
        let speed = at.map_or(0., |at| edge_speed(at.x, (shown.left(), shown.right())));
        if speed == 0. {
            return;
        }
        // The first step as long as a frame at 60 a second; then each as long as its frame was.
        let step = last.map_or(motion::EDGE_SCROLL_STEP / 2, |last| now - last).min(motion::EDGE_SCROLL_STEP);
        if nudge(&self.scroll, px(speed * step.as_secs_f32())) {
            self.edge_frame = Some(now);
            window.request_animation_frame();
        }
    }

    /// A right-click on a task's row: it is selected, and its menu opens at the pointer.
    fn open_menu(&mut self, task: TaskId, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        self.selected = Some(task.clone());
        self.menu = Some(TaskMenu { task, at, submenu: Submenu::None });
        cx.notify();
    }

    /// Tags… (`oyez-task-menu`): the task's tags as a field where its menu was, the vault's
    /// offered as they are typed.
    fn edit_tags(&mut self, task: TaskId, at: gpui::Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        let vault = self.model.read(cx).vault();
        let Ok((_, summary)) = vault.find(&task) else { return };
        let had = summary.tags.clone();
        let known = oyez_core::tags::of_vault(vault);
        let field = cx.new(|cx| TagsField::new(&had, known, window, cx));
        let entered = cx.subscribe_in(&field, window, |view, _, _: &Entered, window, cx| view.keep_tags(window, cx));
        window.focus(&field.focus_handle(cx), cx);
        self.tagging = Some(Tagging { task, at, field, _entered: entered });
        cx.notify();
    }

    /// The tags typed kept: written, if they changed.
    fn keep_tags(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tagging) = self.tagging.take() else { return };
        let tags = tagging.field.read(cx).tags(cx);
        let had = self.model.read(cx).vault().find(&tagging.task).ok().map(|(_, task)| task.tags.clone());
        if had.as_ref() != Some(&tags) {
            self.model.update(cx, |model, cx| model.set_tags(&tagging.task, tags, cx));
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The tags left as they were.
    fn leave_tags(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tagging.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// The tags field, where the menu was: the field, then what it takes, quiet.
    fn tags_element(&self, tagging: &Tagging, cx: &mut Context<Self>) -> AnyElement {
        let panel = menu::panel(layout::TAGS_EDIT_WIDTH)
            .debug_selector(|| "task-tags-edit".into())
            .p(px(layout::TAGS_EDIT_PAD))
            .gap(px(layout::TAGS_EDIT_PAD))
            // A click away keeps them; one on the offers under the field is the field's.
            .on_mouse_down_out(cx.listener(|view, event: &gpui::MouseDownEvent, window, cx| {
                let on_offers = view.tagging.as_ref().is_some_and(|t| t.field.read(cx).over_offers(event.position));
                if !on_offers {
                    view.keep_tags(window, cx);
                }
            }))
            .child(tagging.field.clone())
            .child(div().text_size(px(text::META)).text_color(colour::TEXT_SECONDARY).child(TAGS_EDIT_HINT));
        let corner = gpui::anchored()
            .position_mode(gpui::AnchoredPositionMode::Window)
            .position(tagging.at)
            .snap_to_window_with_margin(px(layout::MENU_BELOW));
        gpui::deferred(corner.child(panel)).with_priority(2).into_any_element()
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    /// Filter ▸ (`oyez-board-filter-menu`): you, the board's people, no one, then its tags, each
    /// ticked while the filter names it; a click ticks it, and the panel stays for the next.
    fn filter_panel(&self, selector: &'static str, cx: &mut Context<Self>) -> gpui::Div {
        let (people, tags) = match self.board.as_deref().and_then(|board| self.model.read(cx).vault().board(board)) {
            Some(board) => board_view::offers(board, &self.filter, self.model.read(cx).me()),
            None => (Vec::new(), Vec::new()),
        };
        let item = |offer: board_view::Offer| {
            let said = offer.text();
            let shown = format!("{selector}-{said}");
            let what = offer.what.clone();
            menu::item(shown, said, if offer.ticked { "\u{2713}" } else { "" }, true, false)
                .on_click(cx.listener(move |view, _, _, cx| view.tick(&what, cx)))
        };
        let people: Vec<_> = people.into_iter().map(item).collect();
        let tags: Vec<_> = tags.into_iter().map(item).collect();
        let has_tags = !tags.is_empty();
        menu::panel(layout::FILTER_MENU_WIDTH)
            .debug_selector(move || selector.into())
            .child(menu::label("assignee"))
            .children(people)
            .when(has_tags, |panel| panel.child(menu::rule()).child(menu::label("tags")).children(tags))
    }

    /// Filter ▸ alone, where the board's ground was right-clicked.
    fn filtering_element(&self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) -> AnyElement {
        let panel = self.filter_panel("board-filter", cx).on_mouse_down_out(cx.listener(|view, _, _, cx| {
            view.filtering = None;
            cx.notify();
        }));
        let corner = gpui::anchored()
            .position_mode(gpui::AnchoredPositionMode::Window)
            .position(at)
            .snap_to_window_with_margin(px(layout::MENU_BELOW));
        gpui::deferred(corner.child(panel)).with_priority(2).into_any_element()
    }

    /// The pointer on or off the title's `▾` (`button`) or its menu: open while on either; off
    /// both, closed once `NEW_MENU_GRACE` has passed, as the `+` menu is (coming back meanwhile
    /// drops the close).
    pub fn hover_views_menu(&mut self, button: Option<bool>, menu: Option<bool>, cx: &mut Context<Self>) {
        let state = &mut self.views_menu;
        if state.hover.moved(button, menu) {
            (state.open, state._closing) = (true, None);
            return cx.notify();
        }
        state._closing = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(motion::NEW_MENU_GRACE).await;
            let _ = view.update(cx, |view, cx| view.close_views_menu(cx));
        }));
    }

    /// A click on the `▾`: its menu open, as the pointer resting there opened it already.
    pub fn open_views_menu(&mut self, cx: &mut Context<Self>) {
        if !self.views_menu.open {
            self.views_menu.open = true;
            cx.notify();
        }
    }

    fn close_views_menu(&mut self, cx: &mut Context<Self>) {
        self.views_menu = ViewsMenu::default();
        cx.notify();
    }

    /// The views menu (`oyez-board-views-menu`) under the title's `▾`: the board's views, each
    /// with what it shows and ⌃1 to ⌃9 (the one shown ticked), all tasks ⌃0, Filter ▸, and Edit
    /// views.yml…. A choice closes it; Filter ▸'s ticks keep it open.
    pub fn views_menu_element(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.views_menu.open {
            return None;
        }
        let filter_shown = |shown: bool| {
            cx.listener(move |view: &mut BoardView, hovered: &bool, _, cx| {
                if *hovered && view.views_menu.filter != shown {
                    view.views_menu.filter = shown;
                    cx.notify();
                }
            })
        };
        let keys = [
            Command::View1,
            Command::View2,
            Command::View3,
            Command::View4,
            Command::View5,
            Command::View6,
            Command::View7,
            Command::View8,
            Command::View9,
        ];
        let views = self.views_here(cx);
        let count = views.len();
        let items = views.into_iter().enumerate().map(|(index, shown)| {
            let here = self.view.as_deref().is_some_and(|name| oyez_core::tags::same(name, &shown.name));
            let key = keys.get(index).map_or(String::new(), |key| keymap::shown(*key).to_string());
            let right = keyed_right(here, &key);
            let selector = format!("views-menu-{}", shown.name);
            let name = shown.name.clone();
            menu::noted(selector, shown.name.clone(), shown.show, right, here).on_hover(filter_shown(false)).on_click(
                cx.listener(move |view, _, _, cx| {
                    view.close_views_menu(cx);
                    view.choose_view(Some(name.clone()), cx);
                }),
            )
        });
        let all_here = self.view.is_none() && self.filter.is_empty();
        let all_right = keyed_right(all_here, &keymap::shown(Command::AllTasks));
        let panel = menu::panel(layout::VIEWS_MENU_WIDTH)
            .id("views-menu")
            .debug_selector(|| "views-menu".into())
            .on_hover(cx.listener(|view, hovered: &bool, _, cx| view.hover_views_menu(None, Some(*hovered), cx)))
            .children(items)
            .child(menu::rule())
            .child(
                menu::item("views-menu-all tasks".into(), "all tasks", all_right, true, all_here)
                    .on_hover(filter_shown(false))
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.close_views_menu(cx);
                        view.choose_view(None, cx);
                    })),
            )
            .child(menu::rule())
            .child(
                menu::item("views-menu-Filter".into(), "Filter", "\u{25B8}", true, self.views_menu.filter)
                    .on_hover(filter_shown(true)),
            )
            .child(
                menu::item("views-menu-Edit views.yml".into(), "Edit views.yml\u{2026}", "", true, false)
                    .on_hover(filter_shown(false))
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.close_views_menu(cx);
                        cx.emit(EditViewsFile);
                    })),
            );
        let beside = px(layout::SUBMENU_GAP - layout::MENU_PAD - layout::HAIRLINE);
        let level = layout::MENU_ITEM_PAD.0 * 2.0 + text::BODY * text::LINE_HEIGHT;
        // Level with Filter: after the views, all tasks and two rules.
        let above = level * (count + 1) as f32 + 2. * (2. * layout::MENU_RULE_MARGIN + layout::HAIRLINE);
        let submenu = self.views_menu.filter.then(|| {
            self.filter_panel("views-menu-filter", cx)
                .id("views-menu-filter-panel")
                .on_hover(cx.listener(|view, hovered: &bool, _, cx| view.hover_views_menu(None, Some(*hovered), cx)))
                .mt(px(above))
                .ml(beside)
        });
        let both = div()
            .flex()
            .items_start()
            .on_mouse_down_out(cx.listener(|view, _, _, cx| view.close_views_menu(cx)))
            .child(panel)
            .children(submenu);
        Some(both.into_any_element())
    }

    /// `save as view…`: the filter's name typed where it was (`oyez-new-view`).
    pub fn start_saving(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| crate::form::input(InputState::new(window, cx)));
        let entered = cx.subscribe_in(&field, window, |view, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                view.save_view(window, cx);
            }
        });
        window.focus(&field.read(cx).focus_handle(cx), cx);
        self.saving = Some(Saving { field, every_board: false, _entered: entered });
        cx.notify();
    }

    /// The name field of a filter being saved, and whether it is for every board.
    pub fn saving(&self) -> Option<(&Entity<InputState>, bool)> {
        self.saving.as_ref().map(|saving| (&saving.field, saving.every_board))
    }

    /// `every board` switched: the view saved for every board, or this one.
    pub fn toggle_every_board(&mut self, cx: &mut Context<Self>) {
        if let Some(saving) = self.saving.as_mut() {
            saving.every_board = !saving.every_board;
            cx.notify();
        }
    }

    /// Escape in the name field: nothing saved, the filter kept, the keyboard back on the board.
    pub fn leave_saving(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// The name typed kept: the filter saved as that view, off the UI thread, and shown as it at
    /// once; one not saved is said, the filter kept. No name typed saves nothing.
    fn save_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(saving) = self.saving.take() else { return };
        window.focus(&self.focus, cx);
        let name = saving.field.read(cx).value().trim().to_string();
        let Some(board) = self.board.clone().filter(|_| !name.is_empty()) else { return cx.notify() };
        let on = (!saving.every_board).then_some(board.as_str());
        let show = self.filter.text();
        let writing = self.model.update(cx, |model, cx| model.save_view(&name, &show, on, cx));
        cx.spawn(async move |view, cx| {
            let saved = writing.await;
            let _ = view.update(cx, |view, cx| match saved {
                Ok(()) => view.choose_view(Some(name.clone()), cx),
                Err(why) => cx.emit(ViewNotSaved { name: name.clone(), why }),
            });
        })
        .detach();
        cx.notify();
    }

    /// The task menu (`oyez-task-menu`): Open, Move to and its columns (its own one grey, not
    /// to be chosen), a hairline, Delete task. Kept in the window.
    fn menu_element(&self, menu: &TaskMenu, cx: &mut Context<Self>) -> AnyElement {
        let task = menu.task.clone();
        let current = self.columns.iter().find(|column| column.rows.iter().any(|row| row.id == task));
        let current = current.map(|column| column.name.clone()).unwrap_or_default();
        let submenu_shown = |shown: Submenu| {
            cx.listener(move |view: &mut BoardView, hovered: &bool, _, cx| {
                if let Some(menu) = view.menu.as_mut().filter(|menu| *hovered && menu.submenu != shown) {
                    menu.submenu = shown;
                    cx.notify();
                }
            })
        };
        let (open, delete) = (task.clone(), task.clone());
        let panel = menu::panel(layout::TASK_MENU_WIDTH)
            .debug_selector(|| "task-menu".into())
            .child(
                menu::item("task-menu-Open".into(), "Open", keymap::shown(Command::OpenSelected), true, false)
                    .on_hover(submenu_shown(Submenu::None))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.close_menu(cx);
                        view.open_task(open.clone(), cx);
                    })),
            )
            .child(
                menu::item("task-menu-Move to".into(), "Move to", "\u{25B8}", true, menu.submenu == Submenu::Move)
                    .on_hover(submenu_shown(Submenu::Move)),
            )
            .child({
                let (task, at) = (task.clone(), menu.at);
                menu::item("task-menu-Tags\u{2026}".into(), "Tags\u{2026}", "", true, false)
                    .on_hover(submenu_shown(Submenu::None))
                    .on_click(cx.listener(move |view, _, window, cx| view.edit_tags(task.clone(), at, window, cx)))
            })
            .child(
                menu::item("task-menu-Filter".into(), "Filter", "\u{25B8}", true, menu.submenu == Submenu::Filter)
                    .on_hover(submenu_shown(Submenu::Filter)),
            )
            .child(menu::rule())
            .child(
                menu::destructive(
                    "task-menu-Delete task".into(),
                    "Delete task",
                    keymap::shown(Command::DeleteSelected),
                    true,
                )
                .on_hover(submenu_shown(Submenu::None))
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.close_menu(cx);
                    cx.emit(DeleteTask(delete.clone()));
                })),
            );
        let columns = self.columns.iter().map(|column| {
            let (name, own) = (column.name.clone(), column.name == current);
            let selector = format!("task-menu-column-{name}");
            let item = menu::item(selector, name.clone(), if own { "current" } else { "" }, !own, false);
            let task = task.clone();
            match own {
                true => item.text_color(colour::TEXT_SECONDARY),
                false => item.on_click(cx.listener(move |view, _, _, cx| {
                    view.close_menu(cx);
                    view.move_to(&task, &name, cx);
                })),
            }
        });
        // Beside the panel, its first item level with Move to, over the panel's border.
        let level = layout::MENU_ITEM_PAD.0 * 2.0 + text::BODY * text::LINE_HEIGHT;
        let beside = px(layout::SUBMENU_GAP - layout::MENU_PAD - layout::HAIRLINE);
        let submenu = match menu.submenu {
            Submenu::None => None,
            Submenu::Move => Some(
                menu::panel(layout::TASK_SUBMENU_WIDTH)
                    .debug_selector(|| "task-menu-move".into())
                    .mt(px(level))
                    .ml(beside)
                    .children(columns),
            ),
            // Level with Filter, the fourth.
            Submenu::Filter => Some(self.filter_panel("task-menu-filter", cx).mt(px(level * 3.)).ml(beside)),
        };
        let both = div()
            .flex()
            .items_start()
            .on_mouse_down_out(cx.listener(|view, _, _, cx| view.close_menu(cx)))
            .child(panel)
            .children(submenu);
        let corner = gpui::anchored()
            .position_mode(gpui::AnchoredPositionMode::Window)
            .position(menu.at)
            .snap_to_window_with_margin(px(layout::MENU_BELOW));
        gpui::deferred(corner.child(both)).with_priority(2).into_any_element()
    }

    /// A column's menu (`oyez-board-column-menu`) under its `···`, its right edge on the
    /// column's: Rename, Edit board.yml… (where the mockup has When a task lands here, with the
    /// column's hook count), Layout for tasks here ▸ (its layouts beside it, at its left, as the menu
    /// hangs from the column's right edge), and Delete column, which only an empty column can be (a
    /// column with tasks says how many) and the board's only done column, where tasks are done,
    /// does not offer, wherever it sits.
    fn column_menu_element(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let column = self.columns.get(index)?;
        let placed = *self.placed.borrow().get(index)?;
        let name = column.name.clone();
        // Its state, and whether it stays: the board's only done column, or its only column.
        let (state, stays) = {
            let vault = self.model.read(cx).vault();
            let config = self.board.as_deref().and_then(|board| vault.board(board)).map(|board| board.config());
            let state = config.map_or(ColumnState::NotStarted, |config| config.state_of(&name));
            (state, config.is_none_or(|config| config.columns.len() == 1 || config.done_columns() == [name.as_str()]))
        };
        let count = column.rows.len();
        let tasks = if count == 0 { String::new() } else { oyez_core::words::count(count, "task") };
        let delete = (!stays).then(|| {
            let item = menu::destructive("column-menu-Delete column".into(), "Delete column", tasks, count == 0);
            match count {
                0 => item.on_click(cx.listener(move |view, _, _, cx| {
                    view.close_column_menu(cx);
                    cx.emit(DeleteColumn(name.clone()));
                })),
                _ => item.text_color(colour::TEXT_SECONDARY),
            }
        });
        // A submenu beside it while its item is under the pointer, until another item is.
        let layouts_shown = |shown: Option<ColumnSubmenu>| {
            cx.listener(move |view: &mut BoardView, hovered: &bool, _, cx| {
                if *hovered && view.column_submenu != shown {
                    view.column_submenu = shown;
                    cx.notify();
                }
            })
        };
        let shown = self.column_submenu;
        let panel = menu::panel(layout::COLUMN_MENU_WIDTH)
            .debug_selector(|| "column-menu".into())
            .child(
                menu::item("column-menu-Rename".into(), "Rename", "", true, false)
                    .on_hover(layouts_shown(None))
                    .on_click(cx.listener(move |view, _, window, cx| view.rename(index, window, cx))),
            )
            // Its hooks are the board's file, edited by hand: oyez runs them (§11), never lists them.
            .child(menu::rule())
            .child({
                let hooks = self.hooks_of(index, cx);
                let said = if hooks == 0 { String::new() } else { oyez_core::words::count(hooks, "hook") };
                let board = self.board.clone().unwrap_or_default();
                menu::item("column-menu-Edit board.yml".into(), "Edit board.yml\u{2026}", said, true, false)
                    .on_hover(layouts_shown(None))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.close_column_menu(cx);
                        cx.emit(EditBoardFile(board.clone()));
                    }))
            })
            .child({
                let said = format!("{} \u{25B8}", self.layout_words(index, cx));
                let item = "column-menu-Layout for tasks here".into();
                let lit = shown == Some(ColumnSubmenu::Layouts);
                menu::item(item, "Layout for tasks here", said, true, lit)
                    .on_hover(layouts_shown(Some(ColumnSubmenu::Layouts)))
            })
            .child({
                let said = format!("{} \u{25B8}", state.title());
                let lit = shown == Some(ColumnSubmenu::States);
                menu::item("column-menu-State".into(), "State", said, true, lit)
                    .on_hover(layouts_shown(Some(ColumnSubmenu::States)))
            })
            .when_some(delete, |panel, delete| panel.child(menu::rule()).child(delete));
        // Beside it, level with its item: below Rename, a rule and Edit board.yml….
        let row = layout::MENU_ITEM_PAD.0 * 2.0 + text::BODY * text::LINE_HEIGHT;
        let level = row * 2.0 + layout::MENU_RULE_MARGIN * 2.0 + layout::HAIRLINE;
        let current = self.layout_words(index, cx);
        let choices = oyez_core::space::Preset::ALL.into_iter().map(Some).chain([None]).map(|layout| {
            let (title, name) = layout.map_or(("none", "none"), |layout| (layout.title(), layout.name()));
            let column = column.name.clone();
            let right = if title == current { "current" } else { "" };
            menu::item(format!("column-layout-{name}"), title, right, true, false).on_click(cx.listener(
                move |view, _, _, cx| {
                    view.close_column_menu(cx);
                    cx.emit(SetLayout { column: column.clone(), layout });
                },
            ))
        });
        // Its states, level with State, one row under Layout's: the column's own grey and
        // `current`; a choice is one line of board.yml, or none once its name and place say it.
        let states = ColumnState::ALL.into_iter().map(|choice| {
            let own = choice == state;
            let selector = format!("column-state-{}{}", choice.name(), if own { "-current" } else { "" });
            let item = menu::item(selector, choice.title(), if own { "current" } else { "" }, !own, false);
            let column = column.name.clone();
            match own {
                true => item.text_color(colour::TEXT_SECONDARY),
                false => item.on_click(cx.listener(move |view, _, _, cx| {
                    view.close_column_menu(cx);
                    cx.emit(SetState { column: column.clone(), state: choice });
                })),
            }
        });
        let beside = px(layout::SUBMENU_GAP - layout::MENU_PAD - layout::HAIRLINE);
        let submenu = match shown {
            Some(ColumnSubmenu::Layouts) => Some(
                menu::panel(layout::TASK_SUBMENU_WIDTH)
                    .debug_selector(|| "column-layouts".into())
                    .mt(px(level))
                    .mr(beside)
                    .children(choices.collect::<Vec<_>>()),
            ),
            Some(ColumnSubmenu::States) => Some(
                menu::panel(layout::TASK_SUBMENU_WIDTH)
                    .debug_selector(|| "column-states".into())
                    .mt(px(level + row))
                    .mr(beside)
                    .children(states.collect::<Vec<_>>()),
            ),
            None => None,
        };
        let both = div()
            .flex()
            .items_start()
            .on_mouse_down_out(cx.listener(|view, _, _, cx| view.close_column_menu(cx)))
            .children(submenu)
            .child(panel);
        let corner = gpui::anchored()
            .anchor(gpui::Anchor::TopRight)
            .position(gpui::point(placed.right(), placed.top() + px(layout::COLUMN_MENU_TOP)))
            .snap_to_window_with_margin(px(layout::MENU_BELOW));
        Some(gpui::deferred(corner.child(both)).with_priority(2).into_any_element())
    }

    /// How the column menu says column `index`'s layout: `review`, `agent + task`, `none`.
    pub fn layout_words(&self, index: usize, cx: &App) -> &'static str {
        let (Some(board), Some(column)) = (self.board.as_deref(), self.columns.get(index)) else { return "none" };
        let vault = self.model.read(cx).vault();
        let layout = vault.board(board).and_then(|board| board.config().layout_of(&column.name));
        layout.map_or("none", |layout| layout.title())
    }

    /// How many hooks `board.yml` runs when a task lands in column `index`.
    fn hooks_of(&self, index: usize, cx: &App) -> usize {
        let (Some(board), Some(column)) = (self.board.as_deref(), self.columns.get(index)) else { return 0 };
        let vault = self.model.read(cx).vault();
        let hooks = |board: &oyez_core::vault::Board| oyez_core::hooks::hooks_for(board.config(), None, &column.name);
        vault.board(board).map_or(0, |board| hooks(board).len())
    }

    fn close_column_menu(&mut self, cx: &mut Context<Self>) {
        self.column_submenu = None;
        if self.column_menu.take().is_some() {
            cx.notify();
        }
    }

    /// Rename: the column's name is a field in its header. Return or clicking away keeps it,
    /// Escape leaves it, as for a tab or a vault.
    fn rename(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_column_menu(cx);
        let Some(name) = self.columns.get(index).map(|column| column.name.clone()) else { return };
        let field = cx.new(|cx| {
            let mut input = crate::form::input(InputState::new(window, cx));
            input.set_value(name, window, cx);
            input
        });
        let kept = cx.subscribe_in(&field, window, |view, field, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                let name = field.read(cx).value().to_string();
                view.keep_name(name, window, cx);
            }
        });
        window.focus(&field.read(cx).focus_handle(cx), cx);
        self.renaming = Some((index, field, kept));
        cx.notify();
    }

    /// The name typed kept: asked of the workspace, and said in the header at once.
    fn keep_name(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some((index, _, _)) = self.renaming.take() else { return };
        let (Some(from), to) = (self.columns.get(index).map(|column| column.name.clone()), name.trim().to_string())
        else {
            return;
        };
        if !to.is_empty() && to != from {
            self.renamed = Some((from.clone(), to.clone()));
            cx.emit(RenameColumn { from, to });
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Escape in the field: the name stays as it was.
    fn leave_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// The rename asked could not be written: the column says its name again.
    pub fn rename_failed(&mut self, cx: &mut Context<Self>) {
        if self.renamed.take().is_some() {
            cx.notify();
        }
    }

    /// Opens a task (a click, or ↵ on the selected one), remembered for the first arrow.
    fn open_task(&mut self, task: TaskId, cx: &mut Context<Self>) {
        self.last_opened = Some(task.clone());
        cx.emit(OpenTask(task));
    }

    /// What a card's agent needs from you was clicked: its space, at the pane that waits.
    fn open_waiting(&mut self, task: TaskId, cx: &mut Context<Self>) {
        self.last_opened = Some(task.clone());
        cx.emit(OpenWaiting(task));
    }

    /// The pointer onto or off a card: its tip shows once it has rested there.
    fn tip_hover(&mut self, task: &TaskId, on: bool, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if on {
            self.tips.enter(task.as_str(), now);
        } else {
            self.tips.leave(task.as_str(), now);
        }
        // Looked at again when it is due: one timer, the next.
        let wait = self.tips.due().map(|due| due.saturating_duration_since(now));
        self._tip_due = wait.map(|wait| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |view, cx| {
                    let now = cx.background_executor().now();
                    view.tips.shown(now);
                    cx.notify();
                });
            })
        });
        cx.notify();
    }

    /// A click or a scroll: no tip shows now, nor waits to.
    fn dismiss_tip(&mut self, cx: &mut Context<Self>) {
        if self.tips.showing().is_some() || self.tips.due().is_some() {
            self.tips.dismiss();
            self._tip_due = None;
            cx.notify();
        }
    }

    /// Settings › Boards' ids switched: every card laid out again, the scroll kept.
    fn follow_ids(&mut self, cx: &App) {
        let ids = crate::prefs::boards(cx).show_ids;
        if std::mem::replace(&mut self.ids, ids) == ids {
            return;
        }
        for (index, (list, column)) in self.lists.iter().zip(&self.columns).enumerate() {
            let top = list.logical_scroll_top();
            let len = self.list_len(index, column);
            list.splice(0..len, len);
            list.scroll_to(top);
        }
    }

    /// Moves the selected task, else the one under the pointer, to the column beside it (⌥← /
    /// ⌥→). The selection goes with it.
    fn move_hovered(&mut self, side: Side, cx: &mut Context<Self>) {
        let Some(id) = self.selected.clone().or_else(|| self.held.clone()).or_else(|| self.hovered.clone()) else {
            return;
        };
        self.held = Some(id.clone());
        let vault = self.model.read(cx).vault();
        let to = vault.find(&id).ok().and_then(|(board, _)| board_view::beside(board, &id, side)).map(String::from);
        if let Some(to) = to {
            self.move_to(&id, &to, cx);
        }
    }

    /// A task moved on the board (a drag, the menu, ⌥← →): written at once; its column's hooks
    /// run once it is, as for a move made anywhere (the workspace, on `Entered`).
    fn move_to(&mut self, task: &TaskId, to: &str, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| model.move_task(task, to, cx));
    }

    /// A task dropped on column `index`: moved there, unless it came from it.
    fn drop_into(&mut self, index: usize, dragged: &DraggedTask, cx: &mut Context<Self>) {
        let Some(to) = self.columns.get(index).map(|column| column.name.clone()) else { return };
        self.held = None;
        self.move_to(&dragged.id, &to, cx);
    }

    /// Builds the columns again from the vault; the screen changes only if they did. A board that
    /// is gone gives way to the first one.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let vault = self.model.read(cx).vault();
        let shown = self.board.as_deref().and_then(|name| vault.board(name)).or_else(|| vault.boards().next());
        let name = shown.map(|board| board.name().to_string());
        let agents = self.model.read(cx).agents().read(cx).agents();
        let code = crate::vaults::code(self.model.read(cx).root(), cx);
        let code = code.as_ref().map(|code| code.read(cx));
        let code_words = |task: &TaskId| code.and_then(|code| code.words(task));
        let model = self.model.read(cx);
        let check_words = |task: &TaskId, column: &str| model.checks(task).and_then(|checks| checks.card(column));
        self.empty = shown.and_then(|board| board_view::empty(board, vault));
        let columns: Vec<ColumnView> = shown.map_or(Vec::new(), |board| {
            board_view::columns(board, SystemTime::now(), &self.rang, agents, &code_words, &check_words)
        });
        // Another board shows in its own view, or whole.
        if name != self.board {
            (self.view, self.filter, self.saving) = (None, Filter::default(), None);
            self.follow_views(name.as_deref(), cx);
        }
        self.all = columns.iter().map(|column| column.rows.len()).sum();
        let columns = board_view::filtered(columns, &self.filter, self.model.read(cx).me());
        // A hook running says how long it has run (`push 3s`): one tick a second while one does.
        if automating(columns.iter()) && !self.ticking {
            self.ticking = true;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(motion::RUN_TICK).await;
                    // The last tick lets go once none runs; one starts again with the next.
                    let go_on = this.update(cx, |view, cx| {
                        view.refresh(cx);
                        view.ticking = automating(view.columns.iter().map(|column| column.as_ref()));
                        view.ticking
                    });
                    if !matches!(go_on, Ok(true)) {
                        return;
                    }
                }
            })
            .detach();
        }
        // A rename asked has landed once its old name is gone from the board.
        if self.renamed.as_ref().is_some_and(|(from, _)| !columns.iter().any(|column| column.name == *from)) {
            self.renamed = None;
        }
        if name != self.board {
            self.board = name;
            self.lists.clear();
            self.scroll.set_offset(gpui::Point::default());
            self.whole.clear();
            // Another board: nothing of this one is selected.
            self.selected = None;
            self.heights.borrow_mut().clear();
        }
        // The selection follows its task; gone, it goes to the next in its column.
        if let Some(selected) = &self.selected {
            let now: Vec<Vec<TaskId>> =
                columns.iter().map(|column| column.rows.iter().map(|row| row.id.clone()).collect()).collect();
            self.selected = selection::after_change(&self.ids(), &now, selected);
        }
        let list_len = |index: usize, column: &ColumnView| self.list_len(index, column);
        if self.lists.len() != columns.len() {
            self.lists = columns
                .iter()
                .enumerate()
                .map(|(index, c)| ListState::new(list_len(index, c), ListAlignment::Top, px(layout::LIST_OVERDRAW)))
                .collect();
        } else {
            if self.columns.iter().map(|c| c.as_ref()).eq(columns.iter()) {
                return;
            }
            for (index, ((list, old), new)) in self.lists.iter().zip(&self.columns).zip(&columns).enumerate() {
                if old.rows != new.rows {
                    // Laid out again, the scroll kept as near as the rows allow.
                    let top = list.logical_scroll_top();
                    let (before, after) = (list_len(index, old), list_len(index, new));
                    list.splice(0..before, after);
                    let item_ix = top.item_ix.min(after.saturating_sub(1));
                    list.scroll_to(ListOffset { item_ix, ..top });
                }
            }
        }
        self.columns = columns.into_iter().map(Rc::new).collect();
        cx.notify();
    }
}

/// How far a scroll moves the board sideways; zero leaves it to the column under the pointer. A
/// trackpad's gesture keeps to the axis it started on (`swipe`), so a diagonal one moves the board
/// or the column, never both; a wheel's notch goes its larger way, and with ⇧ it goes sideways.
fn sideways(event: &ScrollEvent, line_height: Pixels, swipe: &mut OngoingScroll) -> Pixels {
    let mut delta = event.delta.pixel_delta(line_height);
    if event.modifiers.shift && delta.x == px(0.) {
        delta = gpui::point(delta.y, px(0.));
    }
    if event.delta.precise() {
        swipe.filter(&mut delta, event.touch_phase);
    } else if delta.x.abs() <= delta.y.abs() {
        return px(0.);
    }
    delta.x
}

/// The board's sideways offset that shows `column` (its left and right as drawn at `offset`)
/// within `shown`, moved the least it can; its left edge first if it is wider.
fn revealed(offset: Pixels, shown: (Pixels, Pixels), column: (Pixels, Pixels)) -> Pixels {
    if column.0 < shown.0 {
        offset + (shown.0 - column.0)
    } else if column.1 > shown.1 {
        offset - (column.1 - shown.1).min(column.0 - shown.0)
    } else {
        offset
    }
}

/// How fast the board scrolls under a card dragged at `x`, in pixels a second (less is toward the
/// right): within `layout::EDGE_SCROLL_ZONE` of an edge of `shown`, faster the nearer it is.
fn edge_speed(x: Pixels, shown: (Pixels, Pixels)) -> f32 {
    let zone = px(layout::EDGE_SCROLL_ZONE);
    let depth = |inside: Pixels| (1. - inside / zone).clamp(0., 1.);
    let (left, right) = (depth(x - shown.0), depth(shown.1 - x));
    (left - right) * motion::EDGE_SCROLL_SPEED
}

/// Moves the board sideways by `dx`, no further than its ends; whether it moved.
fn nudge(scroll: &ScrollHandle, dx: Pixels) -> bool {
    let (offset, max) = (scroll.offset(), scroll.max_offset());
    let x = (offset.x + dx).clamp(-max.x, px(0.));
    scroll.set_offset(gpui::point(x, offset.y));
    x != offset.x
}

/// How wide `count` columns are at their narrowest, side by side.
fn columns_width(count: usize) -> f32 {
    let gaps = count.saturating_sub(1) as f32 * layout::COLUMN_GAP;
    count as f32 * layout::COLUMN_MIN_WIDTH + gaps
}

/// Whether a hook runs on any of these columns' cards.
fn automating<'a>(mut columns: impl Iterator<Item = &'a ColumnView>) -> bool {
    columns.any(|column| column.rows.iter().any(|row| row.state == RowState::Automating))
}

/// What an empty board says under its first column's header (`oyez-empty-first-run`,
/// `oyez-empty-board`): a title, one sentence, and New task: the vault's first board's main
/// action, solid; another's, a link.
fn empty_block(empty: &board_view::Empty) -> gpui::Div {
    let new_task = |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
        window.dispatch_action(Box::new(crate::workspace::NewTask), cx)
    };
    let key = crate::keymap::shown(crate::keymap::Command::NewTask);
    let action = match empty {
        board_view::Empty::Vault => {
            crate::form::solid_button("board-empty-new", "New task", Some(key)).on_click(new_task).into_any_element()
        }
        board_view::Empty::Board(_) => div()
            .id("board-empty-new")
            .debug_selector(|| "board-empty-new".into())
            .cursor_pointer()
            .on_click(new_task)
            .flex()
            .gap(px(layout::EMPTY_KEY_GAP))
            .text_size(px(text::META))
            .text_color(colour::YOU)
            .child("New task")
            .child(div().text_color(colour::TEXT_SECONDARY).child(key))
            .into_any_element(),
    };
    div()
        .debug_selector(|| "board-empty".into())
        .pt(px(layout::EMPTY_PAD_TOP))
        .flex()
        .flex_col()
        .items_start()
        .text_size(px(text::META))
        .child(div().font_weight(text::SEMIBOLD).child(empty.title()))
        .child(
            div()
                .mt(px(layout::EMPTY_TEXT_GAP.0))
                .mb(px(layout::EMPTY_TEXT_GAP.1))
                .max_w(px(layout::EMPTY_MEASURE))
                .text_color(colour::TEXT_SECONDARY)
                .child(empty.text()),
        )
        .child(action)
}

impl BoardView {
    /// What a vault with no board says (`oyez-empty-vault`): its name, and where a board goes.
    pub fn vault_empty_words(&self, cx: &App) -> (String, String) {
        let root = self.model.read(cx).root();
        let name = crate::vaults::display_name(root, cx);
        let home = std::env::home_dir();
        let folder = oyez_core::paths::tilde(&root.join("boards"), home.as_deref());
        let text = format!("{folder}/ is empty. A board is a folder in it; oyez writes the board.yml for you.");
        (format!("{name} has no boards"), text)
    }

    /// A vault with no board: what it says, and New board, its one action.
    fn vault_empty(&self, cx: &App) -> gpui::Div {
        let (title, text) = self.vault_empty_words(cx);
        let key = crate::keymap::shown(crate::keymap::Command::NewBoard);
        div()
            .debug_selector(|| "vault-empty".into())
            .absolute()
            .top(px(layout::VAULT_EMPTY_TOP))
            .left_0()
            .flex()
            .flex_col()
            .items_start()
            .child(div().text_size(px(text::BODY)).child(title))
            .child(
                div()
                    .mt(px(layout::EMPTY_TEXT_GAP.0))
                    .mb(px(layout::VAULT_EMPTY_BELOW))
                    .max_w(px(layout::VAULT_EMPTY_MEASURE))
                    .text_size(px(text::META))
                    .text_color(colour::TEXT_SECONDARY)
                    .child(text),
            )
            .child(
                crate::form::solid_button("vault-empty-new", "New board", Some(key))
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(crate::workspace::NewBoard), cx)),
            )
    }

    /// How many items `column` (at `index`) lays out for its rows: a finished one quiet, its newest
    /// few and a `27 more` row, unless shown whole.
    fn list_len(&self, index: usize, column: &ColumnView) -> usize {
        let (shown, more) = quiet_shown(column.rows.len(), column.finished, self.whole.contains(&index));
        shown + usize::from(more.is_some())
    }

    /// `27 more` clicked: finished column `index` whole, until you leave the board.
    fn show_whole(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.whole.insert(index) {
            return;
        }
        if let (Some(list), Some(column)) = (self.lists.get_mut(index), self.columns.get(index)) {
            *list = ListState::new(column.rows.len(), ListAlignment::Top, px(layout::LIST_OVERDRAW));
        }
        cx.notify();
    }
}

/// How many of a column's `rows` show, and how many more it says there are: a finished column
/// (`quiet`) shows its newest `QUIET_COLUMN_SHOWN` (`oyez-board-calm`), unless shown `whole`.
fn quiet_shown(rows: usize, quiet: bool, whole: bool) -> (usize, Option<usize>) {
    match quiet && !whole && rows > layout::QUIET_COLUMN_SHOWN {
        true => (layout::QUIET_COLUMN_SHOWN, Some(rows - layout::QUIET_COLUMN_SHOWN)),
        false => (rows, None),
    }
}

impl Focusable for BoardView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for BoardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.edge_scroll(window, cx);
        self.follow_ids(cx);
        let menu = self.menu.clone().map(|menu| self.menu_element(&menu, cx));
        let column_menu = self.column_menu.and_then(|index| self.column_menu_element(index, cx));
        let tagging = self.tagging.as_ref().map(|tagging| self.tags_element(tagging, cx));
        let filtering = self.filtering.map(|at| self.filtering_element(at, cx));
        let this = cx.entity().downgrade();
        let from = self.dragging.as_ref().map(|dragged| dragged.from);
        let dragged = self.dragging.as_ref().map(|dragged| dragged.id.clone());
        // Each column's place, recorded as it is painted: a dragged row's copy keeps its width.
        self.placed.borrow_mut().resize(self.columns.len(), Bounds::default());
        let (selected, hovered) = (self.selected.clone(), self.hovered.clone());
        // A card's tip: the one the pointer rested on, unless a menu is over it; never for being selected.
        let menus = self.menu.is_some() || self.tagging.is_some() || self.dragging.is_some();
        let tipped = self.tips.showing().map(String::from);
        let (tipped, ids) = (Rc::new((tipped, menus)), self.ids);
        let columns = self.columns.iter().zip(&self.lists).enumerate().map(|(index, (column, state))| {
            let (rows, this, dragged, placed) = (column.clone(), this.clone(), dragged.clone(), self.placed.clone());
            let (selected, hovered, heights) = (selected.clone(), hovered.clone(), self.heights.clone());
            let tipped = tipped.clone();
            let (quiet, whole) = (column.finished, self.whole.contains(&index));
            let group = SharedString::from(format!("column-group-{index}"));
            let record = self.placed.clone();
            let field = self.renaming.as_ref().filter(|(at, _, _)| *at == index).map(|(_, field, _)| field.clone());
            // A rename on its way to the files is said at once.
            let name = match &self.renamed {
                Some((from, to)) if *from == column.name => to.clone(),
                _ => column.name.clone(),
            };
            let named = Named { name, field };
            // `no status` only lets cards leave: nothing lands in it.
            let lands = column.name != NO_STATUS;
            div()
                .id(("column", index))
                .debug_selector(move || format!("column-{index}"))
                .group(group.clone())
                .relative()
                .when(lands, |column| {
                    column.on_drop(
                        cx.listener(move |view, dragged: &DraggedTask, _, cx| view.drop_into(index, dragged, cx)),
                    )
                })
                .flex_basis(px(0.))
                .flex_grow(1.)
                .flex_shrink_0()
                .min_w(px(layout::COLUMN_MIN_WIDTH))
                .h_full()
                .flex()
                .flex_col()
                .child(header(
                    index,
                    column,
                    named,
                    (lands && from.is_some() && from != Some(index)).then_some(group),
                    this.clone(),
                ))
                .children((index == 0).then(|| self.empty.as_ref().map(empty_block)).flatten())
                .child(
                    list(state.clone(), move |ix, _, cx| {
                        let (shown, more) = quiet_shown(rows.rows.len(), quiet, whole);
                        if ix >= shown {
                            return rest(index, more.unwrap_or_default(), this.clone());
                        }
                        let row_view = &rows.rows[ix];
                        let veiled = dragged.as_ref() == Some(&row_view.id);
                        let width = placed
                            .borrow()
                            .get(index)
                            .map(|placed| placed.size.width)
                            .filter(|width| *width > px(0.))
                            .unwrap_or(px(layout::COLUMN_MIN_WIDTH));
                        let is_selected = selected.as_ref() == Some(&row_view.id);
                        let hovered = hovered.as_ref() == Some(&row_view.id);
                        let (rested, menus) = &*tipped;
                        let tip = !menus && rested.as_deref() == Some(row_view.id.as_str());
                        let shown = Shown { veiled, selected: is_selected, hovered, quiet, width, ids, tip };
                        let avatar = crate::avatars::avatar(row_view.assignee.as_deref(), cx);
                        row(row_view, index, shown, avatar, heights.clone(), this.clone(), cx.reduce_motion())
                    })
                    // Wider than its column by the selected row's ring, which a list clips.
                    .mx(px(-layout::ROW_RING_REACH))
                    // Inside what it clips: a first row's ring, whole, a little below the header.
                    .pt(px(layout::COLUMN_LIST_PAD_TOP))
                    .flex_1(),
                )
                .child(
                    canvas(
                        move |bounds, _, _| {
                            if let Some(placed) = record.borrow_mut().get_mut(index) {
                                *placed = bounds;
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
        });
        // What scrolls sideways clips, so it reaches past the columns by as much as a selected
        // row's ring does, and is padded back in: the first and last columns' rings stay whole,
        // and so do a column's icons, whose square hover reaches above its header.
        let outset = px(layout::ROW_RING_REACH);
        // It only clips: the board's own listener below scrolls it, so GPUI's leaves it be.
        let scroll = div()
            .id("board-scroll")
            .debug_selector(|| "board-scroll".into())
            .flex_1()
            .h_full()
            .m(-outset)
            .overflow_hidden()
            .track_scroll(&self.scroll)
            // What scrolls is measured by its child, so the child is as wide as the columns are
            // at their narrowest, not the window: else the columns spill out of it, unreachable.
            .child(
                div()
                    .h_full()
                    .w_full()
                    .min_w(px(columns_width(self.columns.len())) + outset * 2.)
                    .p(outset)
                    .flex()
                    .gap(px(layout::COLUMN_GAP))
                    .children(columns),
            );
        // Over the board, a scroll's sideways part moves the board before the column under the
        // pointer sees it (listened to after the columns, so first), and the up-down part goes on
        // to the column.
        let (handle, swipe, board) = (self.scroll.clone(), self.swipe.clone(), cx.entity_id());
        let tips = cx.entity().downgrade();
        let swipes = canvas(
            move |bounds, window, _| window.insert_hitbox(bounds.dilate(outset), HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                // A scroll anywhere on it hides a card's tip first, the board or a column moving:
                // cards slide under a still pointer, and none should show its tip on the way.
                let over = hitbox.clone();
                window.on_mouse_event(move |_: &ScrollEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && over.is_hovered(window) {
                        let _ = tips.update(cx, |view, cx| view.dismiss_tip(cx));
                    }
                });
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
                        return;
                    }
                    let dx = sideways(event, window.line_height(), &mut swipe.borrow_mut());
                    if dx == px(0.) {
                        return;
                    }
                    cx.stop_propagation();
                    if nudge(&handle, dx) {
                        cx.notify(board);
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        div()
            .id("board")
            .debug_selector(|| "board".into())
            .key_context("Board")
            .track_focus(&self.focus)
            // Escape leaves a name as it was, closes a menu, lets go of a drag where it started
            // (nothing moves, nothing is written), else of the selection, else of the filter.
            .on_action(cx.listener(|view, _: &Deselect, window, cx| {
                if view.renaming.is_some() {
                    view.leave_name(window, cx);
                } else if view.tagging.is_some() {
                    view.leave_tags(window, cx);
                } else if view.menu.is_some() {
                    view.close_menu(cx);
                } else if view.filtering.take().is_some() || view.saving.take().is_some() {
                    cx.notify();
                } else if view.views_menu.open {
                    view.close_views_menu(cx);
                } else if view.column_menu.is_some() {
                    view.close_column_menu(cx);
                } else if cx.has_active_drag() {
                    cx.stop_active_drag(window);
                } else if view.selected.take().is_some() {
                    cx.notify();
                } else if view.view.is_none() && !view.filter.is_empty() {
                    // A filter not saved goes; a view is chosen, and stays.
                    view.show_tag(None, cx);
                }
            }))
            // While tags are a field, ↑ and ↓ are its offers', not the selection's.
            .on_action(cx.listener(|view, _: &SelectUp, _, cx| match &view.tagging {
                Some(tagging) => _ = tagging.field.update(cx, |field, cx| field.step(false, cx)),
                None => view.select_toward(Arrow::Up, false, cx),
            }))
            .on_action(cx.listener(|view, _: &SelectDown, _, cx| match &view.tagging {
                Some(tagging) => _ = tagging.field.update(cx, |field, cx| field.step(true, cx)),
                None => view.select_toward(Arrow::Down, false, cx),
            }))
            .on_action(cx.listener(|view, _: &SelectLeft, _, cx| view.select_toward(Arrow::Left, false, cx)))
            .on_action(cx.listener(|view, _: &SelectRight, _, cx| view.select_toward(Arrow::Right, false, cx)))
            .on_action(cx.listener(|view, _: &SelectTop, _, cx| view.select_toward(Arrow::Up, true, cx)))
            .on_action(cx.listener(|view, _: &SelectBottom, _, cx| view.select_toward(Arrow::Down, true, cx)))
            .on_action(cx.listener(|view, _: &SelectFirstColumn, _, cx| view.select_toward(Arrow::Left, true, cx)))
            .on_action(cx.listener(|view, _: &SelectLastColumn, _, cx| view.select_toward(Arrow::Right, true, cx)))
            .on_action(cx.listener(|view, _: &OpenSelected, _, cx| {
                if let Some(task) = view.selected.clone() {
                    view.open_task(task, cx);
                }
            }))
            .on_action(cx.listener(|view, _: &DeleteSelected, _, cx| {
                if let Some(task) = view.selected.clone() {
                    cx.emit(DeleteTask(task));
                }
            }))
            // Near an edge, it scrolls the board; drawn again to start, its frames keep it going.
            .on_drag_move(cx.listener(|view, event: &gpui::DragMoveEvent<DraggedTask>, _, cx| {
                view.drag_at = Some(event.event.position);
                let shown = view.scroll.bounds();
                if view.edge_frame.is_none() && edge_speed(event.event.position.x, (shown.left(), shown.right())) != 0.
                {
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|view, event: &gpui::MouseMoveEvent, _, _| {
                if view.pointer != Some(event.position) {
                    view.pointer = Some(event.position);
                    view.held = None;
                }
            }))
            // A right-click on the board's ground (a card's is its own): Filter ▸ there.
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(|view, event: &gpui::MouseDownEvent, _, cx| {
                    if view.board.is_some() {
                        view.filtering = Some(event.position);
                        cx.notify();
                    }
                }),
            )
            .on_action(cx.listener(|view, _: &AllTasks, _, cx| view.choose_nth_view(None, cx)))
            .on_action(cx.listener(|view, _: &View1, _, cx| view.choose_nth_view(Some(0), cx)))
            .on_action(cx.listener(|view, _: &View2, _, cx| view.choose_nth_view(Some(1), cx)))
            .on_action(cx.listener(|view, _: &View3, _, cx| view.choose_nth_view(Some(2), cx)))
            .on_action(cx.listener(|view, _: &View4, _, cx| view.choose_nth_view(Some(3), cx)))
            .on_action(cx.listener(|view, _: &View5, _, cx| view.choose_nth_view(Some(4), cx)))
            .on_action(cx.listener(|view, _: &View6, _, cx| view.choose_nth_view(Some(5), cx)))
            .on_action(cx.listener(|view, _: &View7, _, cx| view.choose_nth_view(Some(6), cx)))
            .on_action(cx.listener(|view, _: &View8, _, cx| view.choose_nth_view(Some(7), cx)))
            .on_action(cx.listener(|view, _: &View9, _, cx| view.choose_nth_view(Some(8), cx)))
            .on_action(cx.listener(|view, _: &MoveTaskLeft, _, cx| view.move_hovered(Side::Left, cx)))
            .on_action(cx.listener(|view, _: &MoveTaskRight, _, cx| view.move_hovered(Side::Right, cx)))
            .size_full()
            .flex()
            .text_size(px(text::META))
            .line_height(relative(text::LINE_HEIGHT))
            .child(scroll)
            .child(swipes)
            .children(self.board.is_none().then(|| self.vault_empty(cx)))
            .children(menu)
            .children(column_menu)
            .children(tagging)
            .children(filtering)
    }
}

/// A column renamed in its header: the workspace writes it, its tasks with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameColumn {
    pub from: String,
    pub to: String,
}

impl EventEmitter<RenameColumn> for BoardView {}

/// Edit views.yml… chosen in the title's views menu: the vault's views, opened to edit by hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditViewsFile;

impl EventEmitter<EditViewsFile> for BoardView {}

/// A filter that could not be saved as the view `name`, and why: said in the status bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewNotSaved {
    pub name: String,
    pub why: String,
}

impl EventEmitter<ViewNotSaved> for BoardView {}

/// Edit board.yml… chosen in a column's menu: the board's file, opened to edit its hooks by hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditBoardFile(pub String);

impl EventEmitter<EditBoardFile> for BoardView {}

/// Layout for tasks here: a column's layout chosen (`None`: none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetLayout {
    pub column: String,
    pub layout: Option<oyez_core::space::Preset>,
}

impl EventEmitter<SetLayout> for BoardView {}

/// A column's state chosen in its menu (State ▸).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetState {
    pub column: String,
    pub state: ColumnState,
}

impl EventEmitter<SetState> for BoardView {}

/// Which of the column menu's choices show beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColumnSubmenu {
    Layouts,
    States,
}

/// An empty column's Delete column chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteColumn(pub String);

impl EventEmitter<DeleteColumn> for BoardView {}

/// A task's row was clicked: open its space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenTask(pub TaskId);

impl EventEmitter<OpenTask> for BoardView {}

/// What a card's agent needs from you was clicked: open its space at the pane that waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenWaiting(pub TaskId);

impl EventEmitter<OpenWaiting> for BoardView {}

/// ⌘⌫ on the selected task, or Delete task in its menu: delete it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteTask(pub TaskId);

impl EventEmitter<DeleteTask> for BoardView {}

/// A column's `+` was clicked: a new task in that column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewTaskIn(pub String);

impl EventEmitter<NewTaskIn> for BoardView {}

/// A task being dragged: which, and from which column.
#[derive(Clone, Debug)]
pub struct DraggedTask {
    pub id: TaskId,
    pub from: usize,
}

/// A dragged task's copy, under the pointer.
struct DragPreview {
    row: RowView,
    width: Pixels,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(self.width)
            .bg(colour::GROUND)
            .text_color(colour::TEXT)
            .font_family(text::FAMILY)
            .text_size(px(text::META))
            .line_height(relative(text::LINE_HEIGHT))
            .child(row_body(
                &self.row,
                Face {
                    active: true,
                    ground: colour::GROUND,
                    quiet: false,
                    width: self.width,
                    ids: crate::prefs::boards(cx).show_ids,
                    tipped: false,
                },
                crate::avatars::avatar(self.row.assignee.as_deref(), cx),
                cx.reduce_motion(),
                None,
            ))
    }
}

/// A column's name as its header shows it: a field while it is renamed.
struct Named {
    name: String,
    field: Option<Entity<InputState>>,
}

/// A column's name and count, its `···` and `+`, over a hairline; the hairline turns blue while a
/// task dragged from another column is over this one (`drop_group`), where it can land.
fn header(
    index: usize,
    column: &ColumnView,
    named: Named,
    drop_group: Option<SharedString>,
    board: WeakEntity<BoardView>,
) -> impl IntoElement {
    let name: AnyElement = match named.field {
        // Escape is the board's: it leaves the name as it was.
        Some(field) => {
            div().debug_selector(|| "column-rename-field".into()).flex_1().child(Input::new(&field)).into_any_element()
        }
        None => SharedString::from(named.name).into_any_element(),
    };
    let more = board.clone();
    // `no status` is no column of `board.yml`: nothing to rename, nothing to make in it.
    let open = column.name != NO_STATUS;
    div()
        .debug_selector(move || format!("column-header-{index}"))
        .when_some(drop_group, |header, group| {
            header.group_drag_over::<DraggedTask>(group, |style| style.border_color(colour::YOU))
        })
        .flex_none()
        .flex()
        .items_center()
        .pb(px(layout::COLUMN_HEADER_PAD_BOTTOM))
        .border_b(px(layout::HAIRLINE))
        .border_color(colour::HAIRLINE)
        .child(
            // Filling the header up to its buttons: room for the field while it is renamed.
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(layout::COLUMN_HEADER_GAP))
                .text_color(colour::TEXT_SECONDARY)
                .when(open, |named| {
                    // Its state, in the header's grey (`oyez-board`), on the name's x-height: centred
                    // with twice the drop above it, its own centre sits the drop under the line's.
                    let pie = crate::pie::pie(column.pie, layout::PIE, colour::TEXT_SECONDARY);
                    named.child(
                        div()
                            .debug_selector(move || format!("column-pie-{index}"))
                            .mt(px(2. * layout::PIE_DROP))
                            .child(pie),
                    )
                })
                .child(name)
                .child(SharedString::from(column.rows.len().to_string())),
        )
        .when(open, |header| {
            let (vertical, right) = layout::COLUMN_MORE_MARGIN;
            header.child(
                crate::chrome::icon_button_sized(
                    ("column-more", index).into(),
                    format!("column-more-{index}"),
                    "icons/more.svg",
                    layout::COLUMN_ICON,
                    move |_, _, cx| {
                        let _ = more.update(cx, |view, cx| {
                            view.menu = None;
                            view.column_menu = Some(index);
                            cx.notify();
                        });
                    },
                )
                .ml_auto()
                .my(px(vertical))
                .mr(px(right)),
            )
        })
        .when(open, |header| {
            let name = column.name.clone();
            let (vertical, right) = layout::COLUMN_PLUS_MARGIN;
            header.child(
                crate::chrome::icon_button_sized(
                    ("column-new-task", index).into(),
                    format!("column-new-task-{index}"),
                    "icons/plus.svg",
                    layout::COLUMN_ICON,
                    move |_, _, cx| {
                        let _ = board.update(cx, |_, cx| cx.emit(NewTaskIn(name.clone())));
                    },
                )
                .my(px(vertical))
                .mr(px(right)),
            )
        })
}

/// A task's menu, open at `at` (in the window), its Move to or Filter submenu open or neither.
#[derive(Clone, Debug)]
struct TaskMenu {
    task: TaskId,
    at: gpui::Point<Pixels>,
    submenu: Submenu,
}

/// The submenu a task's menu shows beside it, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Submenu {
    None,
    Move,
    Filter,
}

/// What the tags field under the task menu says under it.
const TAGS_EDIT_HINT: &str = "by spaces or commas";

/// What a views menu item says at its right: its key, always, so they read ⌃1, ⌃2 … ⌃0 as the
/// keyboard does (David, 1 January 2027); the one shown ticked before it.
fn keyed_right(here: bool, key: &str) -> String {
    match (here, key.is_empty()) {
        (false, _) => key.to_string(),
        (true, true) => "\u{2713}".to_string(),
        (true, false) => format!("\u{2713}  {key}"),
    }
}

/// The title's views menu: whether the pointer is on its `▾` or on it, whether it is open, its
/// Filter ▸ shown, and the close that waits for the pointer to come back (as the `+` menu's).
#[derive(Default)]
pub struct ViewsMenu {
    hover: menu::Hover,
    open: bool,
    filter: bool,
    _closing: Option<Task<()>>,
}

/// A filter being saved as a view: its name typed, for this board or every board.
pub struct Saving {
    field: Entity<InputState>,
    every_board: bool,
    _entered: Subscription,
}

/// A task's tags as a field, where its menu opened.
struct Tagging {
    task: TaskId,
    at: gpui::Point<Pixels>,
    field: Entity<TagsField>,
    _entered: Subscription,
}

/// How a row is drawn: veiled while it is dragged, ringed while it is selected, its copy as wide
/// as its column.
struct Shown {
    veiled: bool,
    selected: bool,
    /// Under the pointer: on the selected ground.
    hovered: bool,
    /// In a finished column: its title quiet, no line.
    quiet: bool,
    width: Pixels,
    /// It says its id (Settings › Boards).
    ids: bool,
    /// Its tip shows.
    tip: bool,
}

/// A task row in column `column`: it can be hovered (for ⌥← / ⌥→), selected and dragged. Its
/// middle is recorded as it is drawn, for an arrow to the side.
fn row(
    row: &RowView,
    column: usize,
    shown: Shown,
    avatar: Option<Avatar>,
    heights: Rc<RefCell<HashMap<TaskId, f32>>>,
    board: WeakEntity<BoardView>,
    reduce_motion: bool,
) -> AnyElement {
    let Shown { veiled, selected, hovered, quiet, width, ids, tip } = shown;
    let task = row.id.clone();
    let measured = row.id.clone();
    let id = row.id.to_string();
    let (selector, veil) = (format!("row-{id}"), format!("veil-{id}"));
    let preview = row.clone();
    let dragged = DraggedTask { id: task.clone(), from: column };
    let (on_drag_board, on_click_board, tags_board) = (board.clone(), board.clone(), board.clone());
    div()
        .id(SharedString::from(format!("row-{id}")))
        .debug_selector(move || selector)
        .relative()
        .on_hover(move |hovered, _, cx| {
            let _ = board.update(cx, |board, cx| {
                let before = board.hovered.clone();
                if *hovered {
                    board.hovered = Some(task.clone());
                } else if board.hovered.as_ref() == Some(&task) {
                    board.hovered = None;
                }
                // Its ground and its link follow the pointer.
                if board.hovered != before {
                    cx.notify();
                }
                board.tip_hover(&task, *hovered, cx);
            });
        })
        .on_mouse_down(gpui::MouseButton::Left, {
            let board = on_click_board.clone();
            move |_, _, cx| {
                let _ = board.update(cx, |board, cx| board.dismiss_tip(cx));
            }
        })
        .on_click({
            let (board, task) = (on_click_board.clone(), row.id.clone());
            move |_, _, cx| {
                let _ = board.update(cx, |board, cx| board.open_task(task.clone(), cx));
            }
        })
        .on_mouse_down(gpui::MouseButton::Right, {
            let (board, task) = (on_click_board, row.id.clone());
            move |event, _, cx| {
                let _ = board.update(cx, |board, cx| board.open_menu(task.clone(), event.position, cx));
                cx.stop_propagation();
            }
        })
        .on_drag(dragged, move |dragged, _, window, cx| {
            let copy = cx.new(|_| DragPreview { row: preview.clone(), width });
            let board = on_drag_board.clone();
            let _ = board.update(cx, |board, cx| {
                board.dragging = Some(dragged.clone());
                // Where it starts, as a move would say: taken straight to an edge, it scrolls.
                board.drag_at = Some(window.mouse_position());
                cx.notify();
            });
            // However the drag ends (a drop, Escape, a release anywhere), its copy goes.
            cx.observe_release(&copy, move |_, cx| {
                let _ = board.update(cx, |board, cx| {
                    board.dragging = None;
                    board.drag_at = None;
                    cx.notify();
                });
            })
            .detach();
            copy
        })
        .when(selected, |row| {
            // Behind the row (`oyez-task-menu`): the sheet's grey, ringed outside it, reaching
            // past the column so the text does not move.
            let inset = px(layout::HAIRLINE);
            row.child(
                div()
                    .debug_selector(|| "selected-ring".into())
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(inset)
                    .right(inset)
                    .bg(colour::SHEET)
                    .rounded(px(layout::RADIUS))
                    .child(
                        div()
                            .absolute()
                            .top(-inset)
                            .bottom(-inset)
                            .left(-inset)
                            .right(-inset)
                            .border(inset)
                            .border_color(colour::BORDER)
                            .rounded(px(layout::RADIUS + layout::HAIRLINE)),
                    ),
            )
        })
        .when(hovered && !selected, |row| {
            // The selected grey under the pointer (`oyez-board-calm`), the selection ring's shape.
            let inset = px(layout::HAIRLINE);
            row.child(
                div()
                    .debug_selector(|| "hover-ground".into())
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(inset)
                    .right(inset)
                    .bg(colour::SELECTED)
                    .rounded(px(layout::RADIUS)),
            )
        })
        .child(div().mx(px(layout::ROW_RING_REACH)).child(row_body(
            row,
            Face {
                active: hovered || selected,
                ground: if selected {
                    colour::SHEET
                } else if hovered {
                    colour::SELECTED
                } else {
                    colour::GROUND
                },
                quiet,
                width,
                ids,
                tipped: tip,
            },
            avatar,
            reduce_motion,
            Some(tags_board),
        )))
        .child(
            canvas(
                move |bounds, _, _| {
                    heights.borrow_mut().insert(measured.clone(), f32::from(bounds.center().y));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .when(veiled, |row| {
            // A veil of the ground over the whole row, not opacity on each part of it.
            let strength = colour::DRAGGED_ROW_STRENGTH;
            row.child(
                div()
                    .debug_selector(move || veil)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .bg(Hsla::from(colour::GROUND).opacity(1.0 - strength)),
            )
        })
        .into_any_element()
}

/// An assignee's circle at a card's top right: their picture, or their initial in the quiet tone.
pub(crate) fn avatar_circle(avatar: Avatar, id: &str) -> AnyElement {
    let circle = div().flex_none().self_start().size(px(layout::AVATAR)).rounded_full().bg(colour::HAIRLINE);
    match avatar {
        Avatar::Picture(image) => {
            let selector = format!("row-avatar-picture-{id}");
            circle
                .debug_selector(move || selector)
                .child(gpui::img(image).size_full().rounded_full())
                .into_any_element()
        }
        Avatar::Initial(initial) => {
            let selector = format!("row-avatar-initial-{id}");
            circle
                .debug_selector(move || selector)
                .flex()
                .items_center()
                .justify_center()
                .text_color(colour::TEXT_SECONDARY)
                .child(SharedString::from(initial.to_string()))
                .into_any_element()
        }
    }
}

/// How many characters a card's lines hold at `width`: the face is monospaced, and they start
/// after the dot.
fn line_chars(width: Pixels) -> usize {
    let line = f32::from(width) - layout::DOT - layout::ROW_COLUMN_GAP;
    (line / (text::META * text::ADVANCE)).floor().max(0.) as usize
}

/// How many its title's lines hold: as many, less its assignee's circle when it has one.
fn title_chars(width: Pixels, avatar: bool) -> usize {
    let circle = if avatar { layout::AVATAR + layout::ROW_COLUMN_GAP } else { 0. };
    line_chars(width - px(circle))
}

/// A card's title as its state says it (`oyez-card` C, tone first): bright while an agent or a
/// hook is on it (lime, blue, violet, coral), grey at rest, grey and regular in the last column.
fn title_face(state: RowState, quiet: bool) -> (Rgba, gpui::FontWeight) {
    match state {
        _ if quiet => (colour::TEXT_SECONDARY, text::REGULAR),
        RowState::Working | RowState::Waiting | RowState::Automating | RowState::Failed => {
            (colour::TEXT, text::SEMIBOLD)
        }
        RowState::Idle | RowState::Done => (colour::TEXT_SECONDARY, text::SEMIBOLD),
    }
}

/// What a card shows (`oyez-card` C + id): its dot, its title whole and its assignee; its id on a
/// line of its own; one line for what is happening on it, or at rest its work; its tags; and
/// once the pointer has rested on it, its tip. Laid out by `card::lay_out`, so nothing is cut.
/// `board`: the board a click on a tag or a need goes to; none for a dragged card's copy.
fn row_body(
    row: &RowView,
    face: Face,
    avatar: Option<Avatar>,
    reduce_motion: bool,
    board: Option<WeakEntity<BoardView>>,
) -> impl IntoElement {
    let id = row.id.to_string();
    let state = DotState::from(row.state);
    let (title_colour, weight) = title_face(row.state, face.quiet);
    let title_selector = format!("row-title-{id}");
    let laid = card::lay_out(row, line_chars(face.width), face.quiet, face.ids);
    // Past its last line, a title fades into the card's ground rather than ending in `…`.
    let capped = card::title_lines(&row.title, title_chars(face.width, avatar.is_some())) > card::TITLE_LINES;
    let fade = capped.then(|| {
        let selector = format!("row-title-fade-{id}");
        let ground = Hsla::from(face.ground);
        div()
            .debug_selector(move || selector)
            .absolute()
            .bottom_0()
            .right_0()
            .w(relative(0.5))
            .h(px(text::META * text::LINE_HEIGHT))
            .bg(gpui::linear_gradient(
                90.,
                gpui::linear_color_stop(ground.opacity(0.), 0.),
                gpui::linear_color_stop(ground, 1.),
            ))
    });
    let title = row_title(StyledText::new(SharedString::from(row.title.clone())))
        .debug_selector(move || title_selector)
        .font_weight(weight)
        .text_color(title_colour)
        .children(fade);
    // Its id, in the quietest grey, a step up on a ground.
    let id_colour = if face.active { colour::TEXT_SECONDARY } else { colour::QUIET };
    let ids = laid.id.iter().enumerate().map(|(index, line)| {
        let selector = format!("row-id-{id}-{index}");
        div().debug_selector(move || selector).text_color(id_colour).child(SharedString::from(line.clone()))
    });
    let advance = text::META * text::ADVANCE;
    let gap = px(card::TAGS_GAP as f32 * advance);
    let mut tags = tag_words(row, &laid.tags, board.clone()).into_iter();
    let beside: Vec<AnyElement> = tags.by_ref().take(laid.tags.beside.len()).collect();
    let line = (!laid.line.is_empty() || !beside.is_empty()).then(|| {
        let selector = format!("row-line-{id}");
        let parts = laid.line.iter().enumerate().flat_map(|(index, part)| {
            let separator = (index > 0).then(|| div().child(card::SEPARATOR).into_any_element());
            separator.into_iter().chain([line_part(part, &row.id, board.clone())])
        });
        let beside = (!beside.is_empty()).then(|| {
            let selector = format!("row-tags-beside-{id}");
            div()
                .debug_selector(move || selector)
                .when(!laid.line.is_empty(), |tags| tags.ml(gap))
                .flex()
                .gap(gap)
                .children(beside)
        });
        div().debug_selector(move || selector).flex().children(parts).children(beside)
    });
    let tag_lines: Vec<_> = laid
        .tags
        .lines
        .iter()
        .enumerate()
        .map(|(index, words)| {
            let selector = format!("row-tags-{id}-{index}");
            div().debug_selector(move || selector).flex().gap(gap).children(tags.by_ref().take(words.len()))
        })
        .collect();
    let tip = (face.tipped && !laid.tip.is_empty()).then(|| card_tip(&id, &laid.tip));
    // Several agents' dots reach below the one dot's place: the card leaves them room.
    let dots = row.agents.len().max(1) as f32;
    let stack = dots * layout::DOT + (dots - 1.) * layout::DOT_GAP;
    div()
        .relative()
        .py(px(layout::ROW_PAD))
        .border_b(px(layout::HAIRLINE))
        // On a ground, its hairline gives way.
        .border_color(if face.active { gpui::transparent_black().into() } else { colour::HAIRLINE })
        .flex()
        .items_start()
        .gap(px(layout::ROW_COLUMN_GAP))
        .child(div().flex_none().min_h(px(layout::ROW_DOT_TOP + stack)).pt(px(layout::ROW_DOT_TOP)).child(row_dots(
            row,
            state,
            reduce_motion,
        )))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(layout::ROW_GAP))
                .whitespace_nowrap()
                .text_color(colour::TEXT_SECONDARY)
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(layout::ROW_COLUMN_GAP))
                        .whitespace_normal()
                        .child(title)
                        .children(avatar.map(|avatar| avatar_circle(avatar, &id))),
                )
                .children(ids)
                .children(line)
                .children(tag_lines),
        )
        .children(tip)
}

/// One part of a card's line, whole: a failure in coral; what an agent needs from you in blue,
/// a click on it going to the pane that waits (§16: blue where you can act); what runs, its word
/// in the primary tone; the rest, quiet. Then its time.
fn line_part(part: &card::Part, task: &TaskId, board: Option<WeakEntity<BoardView>>) -> AnyElement {
    let id = task.to_string();
    let timed = |word: AnyElement, time: &str| {
        div()
            .flex()
            .child(word)
            .when(!time.is_empty(), |part| part.child(SharedString::from(format!(" {time}"))))
            .into_any_element()
    };
    match part {
        card::Part::Failed => {
            let selector = format!("row-failed-{id}");
            div()
                .debug_selector(move || selector)
                .text_color(colour::FAILED)
                .child(card::Part::FAILED)
                .into_any_element()
        }
        card::Part::Need { words, since } => {
            let selector = format!("row-need-{id}");
            let word = div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector)
                .text_color(colour::YOU)
                .child(SharedString::from(words.clone()));
            let word = match board {
                None => word,
                Some(board) => {
                    let task = task.clone();
                    word.cursor_pointer().hover(|word| word.text_color(colour::YOU_HOVER)).on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        let _ = board.update(cx, |board, cx| board.open_waiting(task.clone(), cx));
                    })
                }
            };
            timed(word.into_any_element(), since)
        }
        card::Part::Doing { word, time } => {
            let selector = format!("row-doing-{id}");
            let word =
                div().debug_selector(move || selector).text_color(colour::TEXT).child(SharedString::from(word.clone()));
            timed(word.into_any_element(), time)
        }
        card::Part::Bell | card::Part::Work(_) => div().child(SharedString::from(part.text())).into_any_element(),
    }
}

/// A card's tags as drawn, in order, beside its line first (`laid.beside`), then its lines':
/// plain words in the quiet tone, a click on one filtering `board` to it, blue under the pointer
/// (§16: where you can act). A tag past a line is in pieces; each piece filters by its tag.
fn tag_words(row: &RowView, laid: &card::Tags, board: Option<WeakEntity<BoardView>>) -> Vec<AnyElement> {
    let id = row.id.to_string();
    let pieces = laid.beside.iter().chain(laid.lines.iter().flatten());
    let (mut tag, mut said, mut piece) = (0, String::new(), 0);
    let mut words = Vec::new();
    for shown in pieces {
        let Some(whole) = row.tags.get(tag).cloned() else { break };
        let selector = if piece == 0 { format!("row-tag-{id}-{tag}") } else { format!("row-tag-{id}-{tag}-{piece}") };
        let word = div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .text_color(colour::QUIET)
            .child(SharedString::from(shown.clone()));
        words.push(match board.clone() {
            None => word.into_any_element(),
            Some(board) => {
                let whole = whole.clone();
                word.cursor_pointer()
                    .hover(|word| word.text_color(colour::YOU))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        let _ = board.update(cx, |board, cx| board.show_tag(Some(whole.clone()), cx));
                    })
                    .into_any_element()
            }
        });
        said.push_str(shown);
        piece += 1;
        if said == format!("#{whole}") {
            (tag, said, piece) = (tag + 1, String::new(), 0);
        }
    }
    words
}

/// A card's tip, under it (`oyez-card`): which hook failed, where and when; its id with ids off;
/// then what the card leaves out, quiet unless it is all there is. Drawn over what is below,
/// never cut by the column.
fn card_tip(id: &str, tip: &card::Tip) -> AnyElement {
    let selector = format!("row-tip-{id}");
    let failed = tip.failed.as_ref().map(|(what, context)| {
        let selector = format!("row-tip-failed-{id}");
        div()
            .debug_selector(move || selector)
            .flex()
            .gap(px(text::META * text::ADVANCE))
            .child(div().text_color(colour::TEXT).child(SharedString::from(what.clone())))
            .child(SharedString::from(context.clone()))
    });
    let said = tip.id.as_ref().map(|said| {
        let selector = format!("row-tip-id-{id}");
        div().debug_selector(move || selector).text_color(colour::TEXT).child(SharedString::from(said.clone()))
    });
    let alone = failed.is_none() && said.is_none();
    let rest = (!tip.rest.is_empty()).then(|| {
        let rest = tip.rest.join(card::SEPARATOR);
        div().when(alone, |rest| rest.text_color(colour::TEXT)).child(SharedString::from(rest))
    });
    let panel = div()
        .debug_selector(move || selector)
        .py(px(layout::TOOLTIP_PAD.0))
        .px(px(layout::TOOLTIP_PAD.1))
        .bg(colour::SHEET)
        .border(px(layout::HAIRLINE))
        .border_color(colour::BORDER)
        .rounded(px(layout::RADIUS))
        .font_family(text::FAMILY)
        .text_size(px(text::META))
        .line_height(relative(text::LINE_HEIGHT))
        .whitespace_nowrap()
        .text_color(colour::TEXT_SECONDARY)
        .flex()
        .flex_col()
        .children(failed)
        .children(said)
        .children(rest);
    let corner = gpui::anchored().snap_to_window_with_margin(px(layout::MENU_BELOW));
    div()
        .absolute()
        .top(relative(1.))
        .mt(px(-layout::CARD_TIP_RISE))
        .left(px(layout::DOT + layout::ROW_COLUMN_GAP))
        .child(gpui::deferred(corner.child(panel)).with_priority(1))
        .into_any_element()
}

/// A row's dot, or with several agents a dot each (`RowView::agents`), stacked down from where its
/// one dot sits: one dot tall in the row's layout, the rest below it, so the card is as tall as
/// with one. Breathing dots share one clock, so they rise and fall together.
fn row_dots(row: &RowView, state: DotState, reduce_motion: bool) -> AnyElement {
    let id = &row.id;
    if row.agents.is_empty() {
        let selector = format!("row-dot-{id}-{}", format!("{:?}", row.state).to_lowercase());
        // No agent live, nothing running or failed there: its column's pie (`oyez-board`), in the
        // idle ring's grey, in the quiet grey once its column is finished.
        let quiet = match row.state {
            RowState::Idle => Some(colour::IDLE_RING),
            RowState::Done => Some(colour::QUIET),
            _ => None,
        };
        let dot = match quiet {
            Some(tone) => {
                let pie = format!("row-pie-{id}");
                div().debug_selector(move || pie).child(crate::pie::pie(row.pie, layout::DOT, tone)).into_any_element()
            }
            None => dot(state, SharedString::from(format!("dot-{id}")), reduce_motion),
        };
        return div().debug_selector(move || selector).child(dot).into_any_element();
    }
    let dots = row.agents.iter().enumerate().map(|(index, lit)| {
        let word = if *lit == Lit::Waiting { "waiting" } else { "working" };
        let selector = format!("row-dots-{id}-{index}-{word}");
        let dot = dot(DotState::from(*lit), SharedString::from(format!("dot-{id}-{index}")), reduce_motion);
        div().flex_none().debug_selector(move || selector).child(dot)
    });
    div().flex_none().h(px(layout::DOT)).flex().flex_col().gap(px(layout::DOT_GAP)).children(dots).into_any_element()
}

/// A task's title on its card: whole, wrapped at its words, up to `card::TITLE_LINES`; past them
/// it stops there, and its last line fades (`row_body`).
fn row_title(title: StyledText) -> gpui::Div {
    div().relative().flex_1().min_w_0().overflow_hidden().line_clamp(card::TITLE_LINES).child(title)
}

/// How a card is drawn beyond its task: on a ground (under the pointer, or selected) and which,
/// in a quiet finished column, how wide, with its id or not, and with its tip.
#[derive(Clone, Copy)]
struct Face {
    active: bool,
    ground: Rgba,
    quiet: bool,
    width: Pixels,
    ids: bool,
    tipped: bool,
}

/// A finished column's `27 more`, under its newest cards: a click shows them all.
fn rest(index: usize, more: usize, board: WeakEntity<BoardView>) -> AnyElement {
    div()
        .id(("column-rest", index))
        .debug_selector(move || format!("column-rest-{index}"))
        .pt(px(layout::ROW_PAD))
        .pl(px(layout::ROW_RING_REACH + layout::DOT + layout::ROW_COLUMN_GAP))
        .text_color(colour::TEXT_SECONDARY)
        .cursor_pointer()
        .hover(|style| style.text_color(colour::TEXT))
        .on_click(move |_, _, cx| {
            let _ = board.update(cx, |board, cx| board.show_whole(index, cx));
        })
        .child(format!("{more} more"))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::test_support::TempDir;
    use gpui::{AppContext, Bounds, Pixels, TestAppContext, VisualTestContext, size};
    use oyez_core::vault::Vault;

    const FILES: &[(&str, &str)] = &[
        ("boards/b/board.yml", "columns: [todo, in-progress, review, done]\n"),
        ("boards/b/shortcuts.md", "---\nstatus: todo\n---\n# Keyboard shortcuts for moving tasks\n"),
        ("boards/b/export-md.md", "---\nstatus: todo\nassignee: david\n---\n# Export a board as markdown\n"),
        ("boards/b/drag-cards.md", "---\nstatus: in-progress\nassignee: david\n---\n# Drag tasks between columns\n"),
        ("boards/b/pane-layout.md", "---\nstatus: review\n---\n# Persist pane layout per task\n"),
        ("boards/b/pty-resize.md", "---\nstatus: done\n---\n# Resize the PTY\n"),
        ("boards/other/x.md", "---\nstatus: todo\n---\n# X\n"),
    ];

    fn board<'a>(
        cx: &'a mut TestAppContext,
        vault: &TempDir,
        width: f32,
    ) -> (Entity<BoardView>, &'a mut VisualTestContext) {
        let root = vault.0.clone();
        let loaded = Vault::load(&root).unwrap();
        let model = cx.new(|cx| VaultModel::new(root, loaded, cx));
        let (view, cx) = cx.add_window_view(|_, cx| BoardView::new(model, Some("b".into()), cx));
        cx.simulate_resize(size(gpui::px(width), gpui::px(700.)));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        (view, cx)
    }

    fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
        cx.debug_bounds(selector).unwrap_or_else(|| panic!("no element `{selector}`"))
    }

    #[gpui::test]
    fn a_column_s_icons_hover_as_squares_their_icon_in_the_middle(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (_, cx) = board(cx, &vault, 1400.);
        for button in ["column-more-1", "column-new-task-1"] {
            let drawn = bounds(cx, button);
            assert_eq!(drawn.size.width, drawn.size.height, "{button}: a square, {drawn:?}");
            // What scrolls sideways clips: the square drawn whole inside it.
            let shown = bounds(cx, "board-scroll");
            let inside = drawn.origin.y >= shown.origin.y && drawn.bottom() <= shown.bottom();
            assert!(inside, "{button}: its hover whole, {drawn:?} in {shown:?}");
        }
    }

    #[gpui::test]
    fn a_card_shows_its_assignee_s_picture_at_its_top_right_and_an_initial_without_one(cx: &mut TestAppContext) {
        let vault = TempDir::vault(&[
            ("boards/b/mine.md", "---\nstatus: todo\nassignee: xd4v\n---\n# Mine\n"),
            ("boards/b/hers.md", "---\nstatus: todo\nassignee: Marie Curie\n---\n# Hers\n"),
            ("boards/b/nobody.md", "---\nstatus: todo\n---\n# Nobody\n"),
        ]);
        let support = TempDir::new();
        // A 40 x 20 PNG, as GitHub would send one; no network in a test.
        let png = oyez_core::base64::decode(
            b"iVBORw0KGgoAAAANSUhEUgAAACgAAAAUCAYAAAD/Rn+7AAAAM0lEQVR4nO3OMQ0AAAjAMOQgEYm4AhVkHDv6N7pyPgs6YNAgHTBokA4YNEgHDBqkAwavLRbbgkpofaoYAAAAAElFTkSuQmCC",
        )
        .unwrap();
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let heard = asked.clone();
        let fetch: crate::avatars::Fetch = std::sync::Arc::new(move |url: &str, to: &std::path::Path| {
            heard.lock().unwrap().push(url.to_string());
            std::fs::write(to, &png).map_err(|e| e.to_string())
        });
        cx.update(|cx| crate::avatars::set_source(crate::avatars::Source { support: support.0.clone(), fetch }, cx));
        let (_view, cx) = board(cx, &vault, 1000.);
        assert!(cx.debug_bounds("row-avatar-initial-hers").is_some(), "not a username: her initial");
        assert!(
            cx.debug_bounds("row-avatar-initial-nobody").is_none()
                && cx.debug_bounds("row-avatar-picture-nobody").is_none()
        );
        let shown = crate::test_support::until(|| {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.debug_bounds("row-avatar-picture-mine").is_some()
        });
        assert!(shown, "xd4v's picture, once loaded");
        let (avatar, title) = (bounds(cx, "row-avatar-picture-mine"), bounds(cx, "row-title-mine"));
        assert!(avatar.left() >= title.right(), "at the right of its title: {avatar:?} {title:?}");
        assert!(avatar.top() <= title.top() + gpui::px(2.), "at its top: {avatar:?} {title:?}");
        assert_eq!(avatar.size.width, gpui::px(layout::AVATAR));
        assert_eq!(*asked.lock().unwrap(), ["https://github.com/xd4v.png?size=64"], "fetched once");
    }

    #[gpui::test]
    fn a_hook_running_says_its_seconds_as_they_go_and_the_board_rests_once_it_ends(cx: &mut TestAppContext) {
        use oyez_core::checks::Checks;
        let vault = TempDir::vault(FILES);
        let (view, cx) = board(cx, &vault, 1000.);
        let model = view.read_with(cx, |view, _| view.model.clone());
        let task = TaskId::parse("pane-layout").unwrap();
        let mut checks = Checks::started("review", SystemTime::now(), &["push".to_string()]);
        checks.running(0, SystemTime::now() - std::time::Duration::from_secs(3));
        model.update(cx, |model, cx| model.set_checks(&task, checks.clone(), cx));
        cx.run_until_parked();
        let doing = |cx: &mut VisualTestContext| {
            view.read_with(cx, |view, _| {
                let row = view.columns.iter().flat_map(|c| c.rows.iter()).find(|r| r.id == task).unwrap();
                row.now.iter().find_map(|part| match part {
                    oyez_core::card::Part::Doing { .. } => Some(part.text()),
                    _ => None,
                })
            })
        };
        assert_eq!(doing(cx).as_deref(), Some("push 3s"));
        std::thread::sleep(std::time::Duration::from_millis(1100));
        cx.executor().advance_clock(motion::RUN_TICK);
        cx.run_until_parked();
        assert_eq!(doing(cx).as_deref(), Some("push 4s"), "drawn again a second on");
        assert!(view.read_with(cx, |view, _| view.ticking), "ticking while it runs");
        checks.ran(0, &[]);
        model.update(cx, |model, cx| model.set_checks(&task, checks, cx));
        cx.executor().advance_clock(motion::RUN_TICK);
        cx.run_until_parked();
        assert_eq!(doing(cx), None);
        assert!(!view.read_with(cx, |view, _| view.ticking), "nothing runs: no tick");
    }

    #[gpui::test]
    fn the_board_shows_its_columns_and_rows(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = board(cx, &vault, 1000.);
        let columns = view.read_with(cx, |view, _| {
            view.columns
                .iter()
                .map(|c| (c.name.clone(), c.rows.iter().map(|r| r.id.to_string()).collect::<Vec<_>>()))
                .collect::<Vec<_>>()
        });
        assert_eq!(columns.len(), 4);
        assert_eq!(columns[0].0, "todo");
        assert_eq!(columns[0].1.len(), 2);
        assert_eq!(columns[3].1, ["pty-resize"]);
        assert_eq!(view.read_with(cx, |view, _| view.board().map(String::from)), Some("b".into()));
    }

    #[gpui::test]
    fn the_board_lays_out_at_the_mockup_s_measures(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        // The mockup's 1440 px window, less the sidebar and the main area's padding.
        let (_, cx) = board(cx, &vault, 1440. - layout::SIDEBAR_WIDTH - 2. * layout::MAIN_PAD.1);
        let (todo, progress) = (bounds(cx, "column-0"), bounds(cx, "column-1"));
        assert_eq!(todo.origin.x, px(0.));
        assert_eq!(progress.origin.x - todo.right(), px(layout::COLUMN_GAP));
        assert_eq!(todo.size.width, progress.size.width, "columns share the width");
        let header = bounds(cx, "column-header-0");
        assert_eq!(header.size.height, px(18. + layout::COLUMN_HEADER_PAD_BOTTOM + layout::HAIRLINE));
        let row = bounds(cx, "row-drag-cards");
        assert_eq!(row.origin.y, header.bottom() + px(layout::COLUMN_LIST_PAD_TOP), "a little air for a ring");
        // Padding, an 18 px title line, the gap, its 18 px id line, padding, a hairline.
        assert_eq!(row.size.height, px(2. * layout::ROW_PAD + 18. + layout::ROW_GAP + 18. + layout::HAIRLINE));
        assert!(cx.debug_bounds("avatar-drag-cards").is_none(), "calm: no avatars");
    }

    #[gpui::test]
    fn each_column_s_pie_sits_before_its_name_on_its_x_height(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (_, cx) = board(cx, &vault, 1440. - layout::SIDEBAR_WIDTH - 2. * layout::MAIN_PAD.1);
        let (header, pie) = (bounds(cx, "column-header-1"), bounds(cx, "column-pie-1"));
        assert_eq!(pie.size, gpui::size(px(layout::PIE), px(layout::PIE)));
        assert_eq!(pie.origin.x, header.origin.x, "first in its header");
        let line = text::META * text::LINE_HEIGHT;
        assert_eq!(pie.center().y, header.top() + px(line / 2. + layout::PIE_DROP), "on the name's x-height");
        for index in 0..4 {
            let at: &'static str = Box::leak(format!("column-pie-{index}").into_boxed_str());
            assert!(cx.debug_bounds(at).is_some(), "every column's");
        }
    }

    #[gpui::test]
    fn a_card_with_no_agent_live_takes_its_column_s_pie_as_its_dot(cx: &mut TestAppContext) {
        let vault = TempDir::vault(&[
            ("boards/b/board.yml", "columns: [todo, ongoing, review, done, canceled]\n"),
            ("boards/b/waits.md", "---\nstatus: todo\n---\n# Waits\n"),
            ("boards/b/idle.md", "---\nstatus: ongoing\n---\n# Idle\n"),
            ("boards/b/busy.md", "---\nstatus: review\n---\n# Busy\n"),
            ("boards/b/shipped.md", "---\nstatus: done\n---\n# Shipped\n"),
            ("boards/b/dropped.md", "---\nstatus: canceled\n---\n# Dropped\n"),
        ]);
        let (view, cx) = board(cx, &vault, 1400.);
        for id in ["waits", "idle", "busy", "shipped", "dropped"] {
            let at: &'static str = Box::leak(format!("row-pie-{id}").into_boxed_str());
            assert_eq!(bounds(cx, at).size, gpui::size(px(layout::DOT), px(layout::DOT)), "{id}: at the dot's size");
        }
        let model = view.read_with(cx, |view, _| view.model.clone());
        let agents = cx.update(|_, cx| model.read(cx).agents().clone());
        let busy = TaskId::parse("busy").unwrap();
        agents.update(cx, |agents, cx| {
            agents.opened(&busy, oyez_core::space::PaneId(0));
            let working = oyez_core::agents::Report::Working;
            agents.report(&busy, oyez_core::space::PaneId(0), working, SystemTime::now(), cx).unwrap();
        });
        drawn(cx);
        assert!(cx.debug_bounds("row-pie-busy").is_none(), "an agent at it: its dot is the agent's");
        assert!(cx.debug_bounds("row-dot-busy-working").is_some());
    }

    #[gpui::test]
    fn a_card_says_its_title_whole_its_id_under_it_and_the_last_column_quietly(cx: &mut TestAppContext) {
        let long = "A title long enough to need more than two lines in a narrow column, and then some more words";
        let mut files: Vec<(String, String)> = vec![
            ("boards/b/board.yml".into(), "columns: [todo, in-progress, review, done]\n".into()),
            ("boards/b/long.md".into(), format!("---\nstatus: todo\n---\n# {long}\n")),
            ("boards/b/busy.md".into(), "---\nstatus: in-progress\n---\n# Busy\n".into()),
        ];
        for n in 0..10 {
            files.push((format!("boards/b/shipped-{n}.md"), format!("---\nstatus: done\n---\n# Shipped {n}\n")));
        }
        let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let vault = TempDir::vault(&files);
        let (view, cx) = board(cx, &vault, 900.);
        let (title, row) = (bounds(cx, "row-title-long"), bounds(cx, "row-long"));
        let lines = oyez_core::card::title_lines(long, title_chars(px(layout::COLUMN_MIN_WIDTH), false));
        assert!(lines > 2, "longer than the old two lines: {lines}");
        assert_eq!(title.size.height, px(lines as f32 * 18.), "whole, never cut");
        assert!(cx.debug_bounds("row-title-fade-long").is_none(), "five lines or fewer: no fade");
        let id = bounds(cx, "row-id-long-0");
        assert_eq!(id.size.height, px(18.), "its id, one line under its title");
        assert!(id.top() >= title.bottom() && id.bottom() <= row.bottom());
        assert!(cx.debug_bounds("row-line-long").is_none(), "nothing happening: nothing more");
        // An agent at work: its dot says it, its tip for how long.
        let model = view.read_with(cx, |view, _| view.model.clone());
        let agents = cx.update(|_, cx| model.read(cx).agents().clone());
        let busy = TaskId::parse("busy").unwrap();
        agents.update(cx, |agents, cx| {
            agents.opened(&busy, oyez_core::space::PaneId(0));
            let working = oyez_core::agents::Report::Working;
            agents.report(&busy, oyez_core::space::PaneId(0), working, SystemTime::now(), cx).unwrap();
        });
        drawn(cx);
        assert!(cx.debug_bounds("row-line-busy").is_none(), "thinking: no line, the dot says it");
        // The done column: its 8 newest, quiet (its id, no line), then how many more; a click shows all.
        assert_eq!(ids(&view, cx, 3).len(), 10);
        let shown = (0..10)
            .filter(|n| cx.debug_bounds(Box::leak(format!("row-shipped-{n}").into_boxed_str())).is_some())
            .count();
        assert_eq!(shown, 8);
        for n in 0..10 {
            let leak = |what: String| -> &'static str { Box::leak(what.into_boxed_str()) };
            if cx.debug_bounds(leak(format!("row-shipped-{n}"))).is_some() {
                assert!(cx.debug_bounds(leak(format!("row-id-shipped-{n}-0"))).is_some(), "its id, as every card's");
                assert!(cx.debug_bounds(leak(format!("row-line-shipped-{n}"))).is_none(), "quiet: no line");
            }
        }
        click(cx, "column-rest-3");
        let shown = (0..10)
            .filter(|n| cx.debug_bounds(Box::leak(format!("row-shipped-{n}").into_boxed_str())).is_some())
            .count();
        assert_eq!(shown, 10, "all of it, until you leave the board");
    }

    #[gpui::test]
    fn done_and_canceled_are_both_quiet_whichever_comes_last(cx: &mut TestAppContext) {
        let mut files: Vec<(String, String)> = vec![
            ("boards/b/board.yml".into(), "columns: [todo, ongoing, done, canceled]\n".into()),
            ("boards/b/busy.md".into(), "---\nstatus: ongoing\n---\n# Busy\n".into()),
        ];
        for n in 0..10 {
            files.push((format!("boards/b/shipped-{n}.md"), format!("---\nstatus: done\n---\n# Shipped {n}\n")));
            files.push((format!("boards/b/dropped-{n}.md"), format!("---\nstatus: canceled\n---\n# Dropped {n}\n")));
        }
        let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let vault = TempDir::vault(&files);
        let (_view, cx) = board(cx, &vault, 1200.);
        let shown = |cx: &mut VisualTestContext, name: &str| {
            let at = |n: usize| Box::leak(format!("row-{name}-{n}").into_boxed_str()) as &'static str;
            (0..10).filter(|n| cx.debug_bounds(at(*n)).is_some()).count()
        };
        assert_eq!((shown(cx, "shipped"), shown(cx, "dropped")), (8, 8), "both quiet: their 8 newest");
        assert!(cx.debug_bounds("row-line-shipped-0").is_none() && cx.debug_bounds("row-line-dropped-0").is_none());
        click(cx, "column-rest-2");
        assert_eq!((shown(cx, "shipped"), shown(cx, "dropped")), (10, 8), "the one clicked shown whole");
        click(cx, "column-rest-3");
        assert_eq!(shown(cx, "dropped"), 10);
    }

    #[gpui::test]
    fn a_title_past_five_lines_fades_its_last_and_a_long_id_breaks_after_a_hyphen(cx: &mut TestAppContext) {
        let past = "Crash on launch after the update when a vault's board.yml has a hook with a multi-line command \
                    and a tab before its first line, seen twice, and then again the day after with another vault";
        let file = format!("---\nstatus: todo\n---\n# {past}\n");
        let vault = TempDir::vault(&[
            ("boards/b/board.yml", "columns: [todo, doing, review, done]\n"),
            ("boards/b/flaky-hook-confirm-and-dmg-tests.md", &file),
        ]);
        let (_, cx) = board(cx, &vault, 4. * layout::COLUMN_MIN_WIDTH + 3. * layout::COLUMN_GAP);
        let title = bounds(cx, "row-title-flaky-hook-confirm-and-dmg-tests");
        assert_eq!(title.size.height, px(oyez_core::card::TITLE_LINES as f32 * 18.), "five lines");
        let fade = bounds(cx, "row-title-fade-flaky-hook-confirm-and-dmg-tests");
        assert_eq!((fade.bottom(), fade.right()), (title.bottom(), title.right()), "over its last line's end");
        let (first, second) = (
            bounds(cx, "row-id-flaky-hook-confirm-and-dmg-tests-0"),
            bounds(cx, "row-id-flaky-hook-confirm-and-dmg-tests-1"),
        );
        assert!(second.top() > first.bottom(), "the id whole, on two lines at the least width");
    }

    #[gpui::test]
    fn with_ids_off_a_card_is_its_title_and_its_tip_says_its_id(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        cx.update(|cx| {
            let off = oyez_core::settings::Boards { show_ids: false, ..Default::default() };
            crate::prefs::know(off, None, cx)
        });
        let (view, cx) = keyed(cx, &vault);
        assert!(cx.debug_bounds("row-id-drag-cards-0").is_none(), "off: no id under its title");
        let height = bounds(cx, "row-drag-cards").size.height;
        assert_eq!(height, px(2. * layout::ROW_PAD + 18. + layout::HAIRLINE), "its title alone");
        // Selected with the arrows, the pointer elsewhere: the ring alone, no tip, even after a rest.
        cx.simulate_keystrokes("down");
        drawn(cx);
        let selected = selected(&view, cx).unwrap();
        let tip: &'static str = Box::leak(format!("row-tip-id-{selected}").into_boxed_str());
        cx.executor().advance_clock(crate::hints::DELAY);
        drawn(cx);
        assert!(cx.debug_bounds(tip).is_none(), "selected: no tip");
        // The pointer resting on it: its tip says its id.
        let card: &'static str = Box::leak(format!("row-{selected}").into_boxed_str());
        let on = bounds(cx, card).center();
        cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
        drawn(cx);
        cx.executor().advance_clock(crate::hints::DELAY);
        drawn(cx);
        assert!(cx.debug_bounds(tip).is_some(), "under the pointer: its tip says its id");
        // Turned on in Settings: every card says it, laid out again at once.
        cx.update(|_, cx| crate::prefs::set_boards(Default::default(), cx));
        drawn(cx);
        assert!(cx.debug_bounds("row-id-drag-cards-0").is_some());
        assert_eq!(bounds(cx, "row-drag-cards").size.height, height + px(layout::ROW_GAP + 18.), "measured again");
    }

    fn ids(view: &Entity<BoardView>, cx: &mut VisualTestContext, column: usize) -> Vec<String> {
        view.read_with(cx, |view, _| view.columns[column].rows.iter().map(|r| r.id.to_string()).collect())
    }

    /// Runs what was set off (the watcher's events, the background reads and writes), then asks
    /// `done`.
    fn settled(cx: &mut VisualTestContext, done: impl Fn(&mut VisualTestContext) -> bool) -> bool {
        cx.run_until_parked();
        done(cx)
    }

    #[gpui::test]
    fn the_board_follows_its_files(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = board(cx, &vault, 1000.);
        vault.write("boards/b/fresh.md", "---\nstatus: todo\n---\n# Fresh\n");
        assert!(
            settled(cx, |cx| ids(&view, cx, 0).first().map(String::as_str) == Some("fresh")),
            "{:?}",
            ids(&view, cx, 0)
        );
        vault.write("boards/b/fresh.md", "---\nstatus: review\n---\n# Fresh\n");
        assert!(settled(cx, |cx| ids(&view, cx, 2).contains(&"fresh".to_string())), "moved by hand to review");
        std::fs::remove_dir_all(vault.0.join("boards/b")).unwrap();
        crate::watch::changed(&vault.0.join("boards/b"));
        assert!(settled(cx, |cx| view.read_with(cx, |v, _| v.board() == Some("other"))), "a board that is gone");
    }

    /// A frame of a 1,000-task board, drawn with the real macOS text system and the bundled font
    /// (the default test platform shapes no text): the first, then each step of a trackpad scroll
    /// through the longest column. `cargo test -p oyez-app -- --ignored a_thousand`; CI sets
    /// `OYEZ_BUDGET_FACTOR=2` for its noisier runners.
    #[test]
    #[ignore = "a benchmark: run with --ignored"]
    fn a_thousand_task_board_scrolls_within_a_frame() {
        use std::time::{Duration, Instant};
        let statuses = [("todo", 400), ("in-progress", 300), ("review", 100), ("done", 200)];
        let mut files = Vec::new();
        for (status, count) in statuses {
            for i in 0..count {
                // Some titles wrap, as real ones do.
                let title =
                    if i % 3 == 0 { "A longer task title that wraps onto a second line here" } else { "Short title" };
                files.push((
                    format!("boards/big/{status}-{i}.md"),
                    format!("---\nstatus: {status}\nassignee: david\n---\n# {title} {i}\n"),
                ));
            }
        }
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
        let vault = TempDir::vault(&files);

        let mut cx = crate::test_support::real_text();
        let root = vault.0.clone();
        let model = cx.new(|cx| VaultModel::new(root.clone(), Vault::load(&root).unwrap(), cx));
        let (view, cx) = cx.add_window_view(|_, cx| BoardView::new(model.clone(), Some("big".into()), cx));
        cx.simulate_resize(size(gpui::px(1344.), gpui::px(800.)));
        let draw = |cx: &mut VisualTestContext| {
            let start = Instant::now();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            start.elapsed()
        };
        let first = draw(cx);
        let column = bounds(cx, "column-0");
        let mut frames = Vec::new();
        for _ in 0..240 {
            cx.simulate_event(gpui::ScrollEvent {
                position: column.center(),
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-40.))),
                ..Default::default()
            });
            frames.push(draw(cx));
        }
        // 240 steps of 40 px: well past the hundredth row, so each frame laid out new rows.
        let top = view.read_with(cx, |view, _| view.lists[0].logical_scroll_top().item_ix);
        assert!(top > 100, "the column scrolled to row {top}");
        frames.sort();
        let (median, p99) = (frames[frames.len() / 2], frames[frames.len() * 99 / 100]);

        // One file edited elsewhere, once the watcher has read it: applied, the columns rebuilt,
        // drawn. The UI thread's whole share of an edit.
        // Every todo task once: 400 samples, so the p99 is a percentile and not one unlucky edit.
        let edited = (0..400).map(|i| {
            let contents = format!("---\nstatus: review\n---\n# Edited {i}\n");
            let change = oyez_core::vault::Change::Written {
                path: format!("boards/big/todo-{i}.md").into(),
                contents,
                modified: Some(std::time::SystemTime::now()),
            };
            let update = crate::vault_model::Update::Files { changes: vec![crate::vault_model::Read::now(change)] };
            let start = Instant::now();
            // As the app does it: the model updated, its event rebuilding the board, then one
            // frame (in tests GPUI draws a changed window as the update's effects settle).
            cx.update(|_, cx| model.update(cx, |model, cx| model.apply(update, cx)));
            start.elapsed()
        });
        let mut edits: Vec<Duration> = edited.collect();
        edits.sort();
        let (edit_median, edit) = (edits[edits.len() / 2], edits[edits.len() * 99 / 100]);
        println!("an edited file, applied and drawn: median {edit_median:?}, p99 {edit:?}");
        println!(
            "1,000 tasks: first frame {first:?}; scrolling to row {top}: median {median:?}, p99 {p99:?} (budget 8 ms)"
        );
        let factor: f64 = std::env::var("OYEZ_BUDGET_FACTOR").ok().and_then(|f| f.parse().ok()).unwrap_or(1.0);
        assert!(p99 < Duration::from_millis(8).mul_f64(factor), "a scrolling frame takes {p99:?}");
        assert!(edit < Duration::from_millis(8).mul_f64(factor), "an edit takes {edit:?} to reach the screen");
    }

    fn status(view: &Entity<BoardView>, cx: &mut VisualTestContext, id: &str) -> Option<String> {
        view.read_with(cx, |view, cx| {
            let vault = view.model.read(cx).vault();
            vault.find(&oyez_core::task::TaskId::parse(id).unwrap()).ok().and_then(|(_, task)| task.status.clone())
        })
    }

    /// A board with the keyboard, and the app's keys bound.
    fn keyed<'a>(cx: &'a mut TestAppContext, vault: &TempDir) -> (Entity<BoardView>, &'a mut VisualTestContext) {
        keyed_at(cx, vault, 1400.)
    }

    /// A board with the keyboard, in a window `width` wide.
    fn keyed_at<'a>(
        cx: &'a mut TestAppContext,
        vault: &TempDir,
        width: f32,
    ) -> (Entity<BoardView>, &'a mut VisualTestContext) {
        let (view, cx) = board(cx, vault, width);
        cx.update(|window, cx| {
            window.focus(&view.focus_handle(cx), cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        (view, cx)
    }

    fn selected(view: &Entity<BoardView>, cx: &mut VisualTestContext) -> Option<String> {
        view.read_with(cx, |view, _| view.selected.as_ref().map(|task| task.to_string()))
    }

    fn drawn(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    #[gpui::test]
    fn a_card_stacks_a_dot_per_agent_waiting_on_you_on_top_its_height_unchanged(cx: &mut TestAppContext) {
        use oyez_core::agents::Report;
        let files: Vec<(String, String)> =
            std::iter::once(("boards/b/board.yml".into(), "columns: [todo, done]\n".into()))
                .chain((0..=6).map(|n| (format!("boards/b/t{n}.md"), format!("---\nstatus: todo\n---\n# Task {n}\n"))))
                .collect();
        let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let vault = TempDir::vault(&files);
        let (view, cx) = board(cx, &vault, 900.);
        let model = view.read_with(cx, |view, _| view.model.clone());
        let agents = cx.update(|_, cx| model.read(cx).agents().clone());
        // Task n has n agents, the first waiting on you, the rest working.
        agents.update(cx, |agents, cx| {
            for n in 1..=6 {
                let task = TaskId::parse(&format!("t{n}")).unwrap();
                for pane in 0..n {
                    let pane = oyez_core::space::PaneId(pane);
                    agents.opened(&task, pane);
                    let report = if pane.0 == 0 { Report::NeedsYou } else { Report::Working };
                    agents.report(&task, pane, report, SystemTime::now(), cx).unwrap();
                }
            }
        });
        drawn(cx);
        let height = bounds(cx, "row-t1").size.height;
        for n in 2..=6 {
            let row: &'static str = Box::leak(format!("row-t{n}").into_boxed_str());
            assert_eq!(bounds(cx, row).size.height, height, "{n} agents: as tall as a card with one");
        }
        let dot = |cx: &mut VisualTestContext, name: String| cx.debug_bounds(Box::leak(name.into_boxed_str()));
        assert!(dot(cx, "row-dots-t1-0-waiting".into()).is_none(), "one agent: its one dot");
        let three = ["waiting", "working", "working"];
        let stack: Vec<_> =
            three.iter().enumerate().map(|(i, lit)| dot(cx, format!("row-dots-t3-{i}-{lit}"))).collect();
        assert!(stack.iter().all(Option::is_some), "blue over two lime: {stack:?}");
        let (top, under) = (stack[0].unwrap(), stack[1].unwrap());
        assert_eq!(under.origin.y - top.bottom(), px(layout::DOT_GAP), "the sidebar's gap, turned");
        assert_eq!(top.origin.x, under.origin.x, "stacked");
        let single = dot(cx, "row-dot-t1-waiting".into()).expect("one agent: its one dot");
        let (one, three) = (bounds(cx, "row-t1"), bounds(cx, "row-t3"));
        assert_eq!(single.origin.y - one.origin.y, top.origin.y - three.origin.y, "the top one where one dot sits");
        assert!(dot(cx, "row-dots-t6-2-working".into()).is_some(), "six: the first 3");
        assert!(dot(cx, "row-dots-t6-3-working".into()).is_none(), "the rest not shown");
    }

    #[gpui::test]
    fn arrows_select_a_task_drawn_ringed_and_escape_lets_go(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed(cx, &vault);
        let first = view.read_with(cx, |view, _| view.columns[0].rows[0].id.to_string());
        let second = view.read_with(cx, |view, _| view.columns[0].rows[1].id.to_string());
        assert_eq!(selected(&view, cx), None);
        cx.simulate_keystrokes("down");
        drawn(cx);
        assert_eq!(selected(&view, cx).as_deref(), Some(first.as_str()), "the first arrow: the first task");
        // The first row's ring is whole, and clear of its column's hairline above it.
        let (ring, header) = (bounds(cx, "selected-ring"), bounds(cx, "column-header-0"));
        assert!(ring.top() - px(layout::HAIRLINE) > header.bottom(), "{ring:?} under {header:?}");
        // The first column's ring and the last's are whole: what scrolls sideways (and clips)
        // reaches past the columns by as much as a ring does.
        let scroll = bounds(cx, "board-scroll");
        let outset = px(layout::ROW_RING_REACH);
        assert!(scroll.left() <= bounds(cx, "column-0").left() - outset, "{scroll:?}");
        let last = view.read_with(cx, |view, _| view.columns.len() - 1);
        let last = bounds(cx, Box::leak(format!("column-{last}").into_boxed_str()));
        assert!(scroll.right() >= last.right() + outset, "{scroll:?} {last:?}");
        // As the menu's ringed row: 8 px past the column on each side, the text where it was.
        let ring = cx.debug_bounds("selected-ring").expect("drawn");
        let column = bounds(cx, "column-0");
        assert_eq!((ring.left(), ring.right()), (column.left() - px(8.), column.right() + px(8.)));
        cx.simulate_keystrokes("down");
        assert_eq!(selected(&view, cx).as_deref(), Some(second.as_str()));
        cx.simulate_keystrokes("right");
        assert_eq!(selected(&view, cx).as_deref(), Some("drag-cards"), "the column beside");
        cx.simulate_keystrokes("right right right");
        assert_eq!(selected(&view, cx).as_deref(), Some("pty-resize"), "to the last column, and no further");
        cx.simulate_keystrokes("escape");
        drawn(cx);
        assert_eq!(selected(&view, cx), None);
        assert!(cx.debug_bounds("selected-ring").is_none());
    }

    #[gpui::test]
    fn a_card_draws_a_failed_check_in_coral_never_what_its_agent_wrote(cx: &mut TestAppContext) {
        use oyez_core::checks::Checks;
        let vault = TempDir::vault(FILES);
        std::fs::write(
            vault.0.join("boards/b/pane-layout.md"),
            "---\nstatus: review\n---\n# Persist pane layout per task\n\n## Implementation\nLayout saves on every change.\n",
        )
        .unwrap();
        let (view, cx) = keyed(cx, &vault);
        let model = view.read_with(cx, |view, _| view.model.clone());
        let mut checks = Checks::started("review", std::time::SystemTime::now(), &["cargo test".into()]);
        checks.stopped();
        let failing = |checks: &mut Checks| {
            checks.checks[0].state = oyez_core::checks::State::Failed;
        };
        failing(&mut checks);
        model.update(cx, |model, cx| model.set_checks(&TaskId::parse("pane-layout").unwrap(), checks, cx));
        drawn(cx);
        assert!(cx.debug_bounds("row-failed-pane-layout").is_some(), "\u{d7} cargo test failed");
        assert!(cx.debug_bounds("row-dot-pane-layout-failed").is_some(), "check failed: a coral dot");
        assert!(cx.debug_bounds("row-summary-pane-layout").is_none(), "what the agent wrote is the task file's");
    }

    #[test]
    fn a_title_is_bright_while_something_is_on_it_grey_at_rest_and_regular_in_the_last_column() {
        for lit in [RowState::Working, RowState::Waiting, RowState::Automating, RowState::Failed] {
            assert_eq!(title_face(lit, false), (colour::TEXT, text::SEMIBOLD), "{lit:?}");
        }
        assert_eq!(title_face(RowState::Idle, false), (colour::TEXT_SECONDARY, text::SEMIBOLD), "at rest");
        assert_eq!(title_face(RowState::Failed, true), (colour::TEXT_SECONDARY, text::REGULAR), "the last column");
        assert_eq!(title_face(RowState::Done, true), (colour::TEXT_SECONDARY, text::REGULAR));
    }

    #[test]
    fn a_card_s_lines_hold_as_many_characters_as_its_width_less_the_dot_its_title_less_its_avatar() {
        // The drawing's cards (`oyez-card`): 28 characters at the least width, 39 at 300 px.
        assert_eq!(line_chars(px(layout::COLUMN_MIN_WIDTH)), 28);
        assert_eq!(line_chars(px(300.)), 39);
        assert_eq!(line_chars(px(0.)), 0);
        assert_eq!(title_chars(px(layout::COLUMN_MIN_WIDTH), true), 24);
        assert_eq!(title_chars(px(300.), true), 35);
        assert_eq!(title_chars(px(300.), false), 39);
    }

    #[gpui::test]
    fn a_failed_hook_fits_a_card_at_its_narrowest_and_its_tip_says_the_rest(cx: &mut TestAppContext) {
        use oyez_core::checks::{Checks, State};
        // The screenshot (29 December 2026): `· running 42s · × bring mai`, cut at the card's edge.
        let task = "the-app-follows-its-repo-to-oyez-sh";
        let file = format!("boards/b/{task}.md");
        let mut files = FILES.to_vec();
        files.push((&file, "---\nstatus: review\n---\n# The app follows its repo to oyez-sh\n"));
        let vault = TempDir::vault(&files);
        let (view, cx) = board(cx, &vault, 4. * layout::COLUMN_MIN_WIDTH + 3. * layout::COLUMN_GAP);
        let model = view.read_with(cx, |view, _| view.model.clone());
        let id = TaskId::parse(task).unwrap();
        let mut checks = Checks::started("review", SystemTime::now(), &["bring main in".into()]);
        checks.checks[0].state = State::Failed;
        model.update(cx, |model, cx| model.set_checks(&id, checks, cx));
        // An agent fixing it: lime, its line still the failure's.
        let agents = cx.update(|_, cx| model.read(cx).agents().clone());
        agents.update(cx, |agents, cx| {
            agents.opened(&id, oyez_core::space::PaneId(0));
            let working = oyez_core::agents::Report::Working;
            agents.report(&id, oyez_core::space::PaneId(0), working, SystemTime::now(), cx).unwrap();
        });
        drawn(cx);
        let leak = |what: &str| -> &'static str { Box::leak(format!("{what}-{task}").into_boxed_str()) };
        let (row, failed) = (bounds(cx, leak("row")), bounds(cx, leak("row-failed")));
        assert!(
            row.size.width <= px(layout::COLUMN_MIN_WIDTH + 2. * layout::ROW_RING_REACH),
            "at its narrowest: {row:?}"
        );
        assert!(failed.right() <= row.right(), "whole, inside its card: {failed:?} in {row:?}");
        assert_eq!(bounds(cx, leak("row-line")).size.height, px(18.), "one line");
        assert!(cx.debug_bounds(Box::leak(format!("row-dot-{task}-working").into_boxed_str())).is_some(), "lime");
        // The pointer resting on it: its tip, which hook, where and when.
        assert!(cx.debug_bounds(leak("row-tip")).is_none());
        cx.simulate_mouse_move(row.center(), None, gpui::Modifiers::default());
        drawn(cx);
        assert!(cx.debug_bounds(leak("row-tip")).is_none(), "a pass shows nothing");
        cx.executor().advance_clock(crate::hints::DELAY);
        drawn(cx);
        assert!(cx.debug_bounds(leak("row-tip-failed")).is_some(), "bring main in failed · now");
        let tip = bounds(cx, leak("row-tip"));
        let foot = row.bottom() - px(layout::CARD_TIP_RISE + layout::HAIRLINE);
        assert!(tip.top() >= foot, "under its card, over its foot: {tip:?} {row:?}");
        // A scroll hides it, and a card sliding under the still pointer waits for its own rest.
        cx.simulate_event(gpui::ScrollEvent {
            position: row.center(),
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-4.))),
            ..Default::default()
        });
        drawn(cx);
        assert!(cx.debug_bounds(leak("row-tip")).is_none(), "a scroll: gone");
    }

    #[gpui::test]
    fn a_card_s_tags_are_every_one_whole_beside_its_line_or_under_it(cx: &mut TestAppContext) {
        use oyez_core::checks::{Checks, State};
        let mut files = FILES.to_vec();
        files.push((
            "boards/b/sign-in.md",
            "---\nstatus: review\ntags: [app, phase-5, auth]\n---\n# Sign in with GitHub\n",
        ));
        let vault = TempDir::vault(&files);
        let failing = |view: &Entity<BoardView>, cx: &mut VisualTestContext| {
            let model = view.read_with(cx, |view, _| view.model.clone());
            let mut checks = Checks::started("review", SystemTime::now(), &["bring main in".into()]);
            checks.checks[0].state = State::Failed;
            model.update(cx, |model, cx| model.set_checks(&TaskId::parse("sign-in").unwrap(), checks, cx));
            drawn(cx);
        };
        let (view, cx) = board(cx, &vault, 4. * layout::COLUMN_MIN_WIDTH + 3. * layout::COLUMN_GAP);
        failing(&view, cx);
        let (row, line) = (bounds(cx, "row-sign-in"), bounds(cx, "row-line-sign-in"));
        let tags = bounds(cx, "row-tags-sign-in-0");
        for tag in ["row-tag-sign-in-0", "row-tag-sign-in-1", "row-tag-sign-in-2"] {
            assert!(bounds(cx, tag).right() <= row.right(), "{tag}: every one, whole, in its card");
        }
        assert!(cx.debug_bounds("row-tags-more-sign-in").is_none(), "no `+2`");
        assert!(tags.top() > line.bottom(), "at the least width, on a line of their own: {tags:?} {line:?}");
        assert!(cx.debug_bounds("row-tags-beside-sign-in").is_none());
        cx.simulate_resize(size(gpui::px(1400.), gpui::px(700.)));
        drawn(cx);
        let (line, beside) = (bounds(cx, "row-line-sign-in"), bounds(cx, "row-tags-beside-sign-in"));
        assert_eq!(beside.top(), line.top(), "wider: beside the line's words");
    }

    #[gpui::test]
    fn what_an_agent_needs_is_blue_and_a_click_on_it_goes_to_the_pane_that_waits(cx: &mut TestAppContext) {
        use oyez_core::agents::{Detail, Report};
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed(cx, &vault);
        let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let (opened, waited) = (heard.clone(), heard.clone());
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, open: &OpenTask, _| opened.borrow_mut().push(format!("open {}", open.0)))
                .detach();
            cx.subscribe(&view, move |_, open: &OpenWaiting, _| {
                waited.borrow_mut().push(format!("waiting {}", open.0))
            })
            .detach();
        });
        let model = view.read_with(cx, |view, _| view.model.clone());
        let agents = cx.update(|_, cx| model.read(cx).agents().clone());
        let task = TaskId::parse("drag-cards").unwrap();
        agents.update(cx, |agents, cx| {
            agents.opened(&task, oyez_core::space::PaneId(0));
            let asks = Detail { message: Some("Claude needs your permission to use Bash".into()), ..Detail::default() };
            agents
                .report_with(&task, oyez_core::space::PaneId(0), Report::NeedsYou, asks, SystemTime::now(), cx)
                .unwrap();
        });
        drawn(cx);
        click(cx, "row-need-drag-cards");
        assert_eq!(*heard.borrow(), ["waiting drag-cards"], "to its pane, not only its space");
        click(cx, "row-title-drag-cards");
        assert_eq!(*heard.borrow(), ["waiting drag-cards", "open drag-cards"], "anywhere else: its space");
    }

    #[gpui::test]
    fn a_task_in_review_opens_like_any_other(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed(cx, &vault);
        let said = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let opening = said.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, open: &OpenTask, _| opening.borrow_mut().push(open.0.to_string())).detach();
        });
        // On the selected ground under the pointer (`oyez-board-calm`), with no link of its own.
        let card = bounds(cx, "row-pane-layout").center();
        cx.simulate_mouse_move(card, None, gpui::Modifiers::default());
        drawn(cx);
        assert!(cx.debug_bounds("hover-ground").is_some());
        assert!(cx.debug_bounds("sign-off-link-pane-layout").is_none(), "no sign-off any more");
        // ↵ on it: its space, as for any task. (The pointer is on its row: the first arrow selects it.)
        cx.simulate_keystrokes("down enter");
        assert_eq!(selected(&view, cx).as_deref(), Some("pane-layout"));
        assert_eq!(*said.borrow(), ["pane-layout"]);
    }

    #[gpui::test]
    fn command_arrows_go_all_the_way(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed(cx, &vault);
        let column = |view: &Entity<BoardView>, cx: &mut VisualTestContext, index: usize| {
            view.read_with(cx, |view, _| {
                view.columns[index].rows.iter().map(|row| row.id.to_string()).collect::<Vec<_>>()
            })
        };
        let todo = column(&view, cx, 0);
        cx.simulate_keystrokes("cmd-down");
        drawn(cx);
        assert_eq!(selected(&view, cx).as_ref(), todo.last(), "with none selected: from the first, to the bottom");
        cx.simulate_keystrokes("cmd-up");
        assert_eq!(selected(&view, cx).as_ref(), todo.first(), "the top");
        cx.simulate_keystrokes("cmd-right");
        drawn(cx);
        assert_eq!(selected(&view, cx).as_deref(), Some("pty-resize"), "the last column with tasks");
        cx.simulate_keystrokes("cmd-left");
        assert_eq!(selected(&view, cx).as_ref(), todo.first(), "the first, nearest the same height");
    }

    #[gpui::test]
    fn tags_from_the_task_menu_are_a_field_in_its_place_return_keeps_them_escape_leaves_them(cx: &mut TestAppContext) {
        let mut files = FILES.to_vec();
        files.push(("boards/b/pricing.md", "---\nstatus: todo\ntags: [web]\n---\n# Pricing\n"));
        files.push(("boards/b/kit.md", "---\nstatus: done\ntags: [ui, uikit]\n---\n# Kit\n"));
        let vault = TempDir::vault(&files);
        let file = vault.0.join("boards/b/pricing.md");
        cx.update(gpui_base::init);
        let (view, cx) = keyed(cx, &vault);
        let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let said = asked.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, delete: &DeleteTask, _| said.borrow_mut().push(delete.0.to_string())).detach();
        });
        let at = bounds(cx, "row-pricing").center();
        right_click(cx, at);
        click(cx, "task-menu-Tags\u{2026}");
        assert!(cx.debug_bounds("task-menu").is_none(), "the field in its place");
        assert!(cx.debug_bounds("task-tags-edit").is_some());
        cx.simulate_keystrokes("cmd-backspace cmd-backspace left alt-left");
        drawn(cx);
        assert!(asked.borrow().is_empty(), "the field's keys, never the board's: nothing deleted");
        cx.simulate_input(" nothing");
        cx.simulate_keystrokes("escape");
        drawn(cx);
        assert!(cx.debug_bounds("task-tags-edit").is_none());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), files[files.len() - 2].1, "left as it was");
        right_click(cx, at);
        click(cx, "task-menu-Tags\u{2026}");
        cx.simulate_input(" u");
        drawn(cx);
        assert!(cx.debug_bounds("tags-offer-1").is_some(), "ui, uikit");
        cx.simulate_keystrokes("down enter");
        drawn(cx);
        assert!(cx.debug_bounds("task-tags-edit").is_some(), "the offer taken, not the field done");
        // An offer under the field's panel, clicked: taken, the field still open.
        cx.simulate_keystrokes("cmd-a backspace");
        cx.simulate_input("web u");
        drawn(cx);
        let (offer, panel) = (bounds(cx, "tags-offer-1"), bounds(cx, "task-tags-edit"));
        assert!(offer.center().y > panel.bottom(), "the case: below the panel, {offer:?} {panel:?}");
        cx.simulate_click(offer.center(), gpui::Modifiers::default());
        drawn(cx);
        assert!(cx.debug_bounds("task-tags-edit").is_some(), "a click on an offer is not a click away");
        cx.simulate_keystrokes("enter");
        drawn(cx);
        assert!(cx.debug_bounds("task-tags-edit").is_none());
        let written = std::fs::read_to_string(&file).unwrap();
        assert!(written.contains("\ntags: [web, uikit]\n"), "{written}");
    }

    #[gpui::test]
    fn a_click_on_a_tag_shows_only_its_tasks_in_their_columns_until_escape(cx: &mut TestAppContext) {
        let mut files = FILES.to_vec();
        files.push(("boards/b/pricing.md", "---\nstatus: todo\ntags: [web, copy]\n---\n# Pricing\n"));
        files.push(("boards/b/site.md", "---\nstatus: done\ntags: [Web]\n---\n# Site\n"));
        let vault = TempDir::vault(&files);
        let (view, cx) = keyed(cx, &vault);
        let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let said = opened.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, open: &OpenTask, _| said.borrow_mut().push(open.0.to_string())).detach();
        });
        let all = view.read_with(cx, |view, _| view.task_count());
        click(cx, "row-tag-pricing-0");
        assert!(opened.borrow().is_empty(), "the tag's click, not the card's");
        assert_eq!(view.read_with(cx, |view, _| view.filter().text()), "#web");
        assert_eq!(view.read_with(cx, |view, _| (view.task_count(), view.all_tasks())), (2, all));
        assert_eq!(ids(&view, cx, 0), ["pricing"]);
        assert_eq!(ids(&view, cx, 3), ["site"], "in any case, every column in its place");
        assert!(cx.debug_bounds("row-tag-pricing-0").is_some(), "#copy");
        assert!(cx.debug_bounds("row-tag-pricing-1").is_none(), "#web unsaid");
        cx.simulate_keystrokes("escape");
        drawn(cx);
        assert_eq!(view.read_with(cx, |view, _| (view.filter().is_empty(), view.task_count())), (true, all));
    }

    #[test]
    fn the_tags_field_says_what_it_reads_never_that_return_keeps() {
        // No hint says what every Mac app does (David, 1 January 2027).
        assert_eq!(TAGS_EDIT_HINT, "by spaces or commas");
    }

    #[test]
    fn every_view_in_the_menu_says_its_key_the_one_shown_ticked_before_it() {
        assert_eq!(keyed_right(false, "\u{2303}2"), "\u{2303}2");
        assert_eq!(keyed_right(true, "\u{2303}1"), "\u{2713}  \u{2303}1", "its key kept");
        assert_eq!(keyed_right(true, ""), "\u{2713}", "a tenth view, with no key");
    }

    const VIEWS: &str = "views:\n  - name: davids\n    show: \"@david\"\n  - name: web\n    show: \"#web\"\n    boards: [b]\n  - name: elsewhere\n    boards: [other]\n";

    /// A board whose vault has views, read.
    fn with_views<'a>(cx: &'a mut TestAppContext, vault: &TempDir) -> (Entity<BoardView>, &'a mut VisualTestContext) {
        let (view, cx) = keyed(cx, vault);
        assert!(settled(cx, |cx| view.read_with(cx, |view, cx| view.views_here(cx).len() == 2)), "read");
        (view, cx)
    }

    fn filter_text(view: &Entity<BoardView>, cx: &mut VisualTestContext) -> (Option<String>, String) {
        view.read_with(cx, |view, _| (view.view().map(String::from), view.filter().text()))
    }

    #[gpui::test]
    fn control_and_a_digit_shows_the_board_s_view_in_views_yml_s_order_and_zero_all_its_tasks(cx: &mut TestAppContext) {
        let mut files = FILES.to_vec();
        files.push(("boards/b/pricing.md", "---\nstatus: todo\ntags: [web]\n---\n# Pricing\n"));
        files.push(("views.yml", VIEWS));
        let vault = TempDir::vault(&files);
        let (view, cx) = with_views(cx, &vault);
        let all = view.read_with(cx, |view, _| view.task_count());
        cx.simulate_keystrokes("ctrl-1");
        drawn(cx);
        assert_eq!(filter_text(&view, cx), (Some("davids".into()), "@david".into()));
        assert_eq!(ids(&view, cx, 0), ["export-md"]);
        assert_eq!(ids(&view, cx, 1), ["drag-cards"]);
        let avatar = view.read_with(cx, |view, _| view.columns[0].rows[0].assignee.clone());
        assert_eq!(avatar, None, "every card is david's: none says it");
        cx.simulate_keystrokes("escape");
        drawn(cx);
        assert_eq!(filter_text(&view, cx).0.as_deref(), Some("davids"), "a view is chosen, and stays");
        cx.simulate_keystrokes("ctrl-2");
        drawn(cx);
        assert_eq!(filter_text(&view, cx), (Some("web".into()), "#web".into()));
        assert_eq!(view.read_with(cx, |view, _| (view.task_count(), view.all_tasks())), (1, all));
        cx.simulate_keystrokes("ctrl-3");
        drawn(cx);
        assert_eq!(filter_text(&view, cx).0.as_deref(), Some("web"), "no third here: nothing changes");
        let kept = view.read_with(cx, |view, cx| view.model.read(cx).chosen_view("b").map(String::from));
        assert_eq!(kept.as_deref(), Some("web"), "kept as the board's");
        cx.simulate_keystrokes("ctrl-0");
        drawn(cx);
        assert_eq!(filter_text(&view, cx), (None, String::new()));
        assert_eq!(view.read_with(cx, |view, _| view.task_count()), all);
    }

    #[gpui::test]
    fn a_view_follows_views_yml_and_one_gone_shows_all_tasks(cx: &mut TestAppContext) {
        let mut files = FILES.to_vec();
        files.push(("views.yml", VIEWS));
        let vault = TempDir::vault(&files);
        let (view, cx) = with_views(cx, &vault);
        view.update(cx, |view, cx| view.choose_view(Some("davids".into()), cx));
        vault.write("views.yml", &VIEWS.replace("show: \"@david\"", "show: \"@david #x\""));
        view.update(cx, |view, cx| view.model.update(cx, |model, cx| model.read_views(cx)));
        assert!(settled(cx, |cx| filter_text(&view, cx).1 == "#x @david"), "{:?}", filter_text(&view, cx));
        vault.write("views.yml", "views:\n");
        view.update(cx, |view, cx| view.model.update(cx, |model, cx| model.read_views(cx)));
        assert!(settled(cx, |cx| filter_text(&view, cx) == (None, String::new())), "{:?}", filter_text(&view, cx));
    }

    #[gpui::test]
    fn filter_in_a_task_s_menu_ticks_a_person_and_stays_open_for_the_next(cx: &mut TestAppContext) {
        let mut files = FILES.to_vec();
        files.push(("boards/b/pricing.md", "---\nstatus: todo\ntags: [web]\n---\n# Pricing\n"));
        let vault = TempDir::vault(&files);
        let (view, cx) = keyed(cx, &vault);
        let row = bounds(cx, "row-shortcuts").center();
        right_click(cx, row);
        let filter = bounds(cx, "task-menu-Filter").center();
        cx.simulate_mouse_move(filter, None, gpui::Modifiers::default());
        drawn(cx);
        assert!(cx.debug_bounds("task-menu-filter-me").is_some(), "you first");
        assert!(cx.debug_bounds("task-menu-filter-no one").is_some());
        click(cx, "task-menu-filter-david");
        assert_eq!(filter_text(&view, cx), (None, "@david".into()));
        assert!(cx.debug_bounds("task-menu-filter-#web").is_some(), "still open, for the next");
        click(cx, "task-menu-filter-#web");
        assert_eq!(filter_text(&view, cx), (None, "#web @david".into()));
        assert!(ids(&view, cx, 0).is_empty(), "every tag, and any person");
    }

    #[gpui::test]
    fn a_right_click_on_the_board_s_ground_opens_filter_there(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed(cx, &vault);
        let ground = bounds(cx, "board").bottom_right() - gpui::point(px(40.), px(40.));
        right_click(cx, ground);
        assert!(cx.debug_bounds("board-filter").is_some());
        click(cx, "board-filter-no one");
        assert_eq!(filter_text(&view, cx), (None, "@none".into()));
        assert_eq!(ids(&view, cx, 0), ["shortcuts"]);
        cx.simulate_keystrokes("escape escape");
        drawn(cx);
        assert!(cx.debug_bounds("board-filter").is_none());
        assert_eq!(filter_text(&view, cx), (None, String::new()), "a filter not saved goes with Escape");
    }

    /// `save as view…`, `name` typed, and Return: the field is the title bar's, not drawn here.
    fn name_and_save(view: &Entity<BoardView>, cx: &mut VisualTestContext, name: &str) {
        view.update_in(cx, |view, window, cx| {
            if view.saving.is_none() {
                view.start_saving(window, cx);
            }
            let field = view.saving.as_ref().unwrap().field.clone();
            field.update(cx, |field, cx| field.set_value(name.to_string(), window, cx));
            view.save_view(window, cx);
        });
    }

    #[gpui::test]
    fn a_filter_saved_as_a_view_is_written_for_its_board_and_shown_as_it(cx: &mut TestAppContext) {
        let mut files = FILES.to_vec();
        files.push(("boards/b/pricing.md", "---\nstatus: todo\ntags: [web]\n---\n# Pricing\n"));
        let vault = TempDir::vault(&files);
        let (view, cx) = keyed(cx, &vault);
        view.update(cx, |view, cx| view.show_tag(Some("web".into()), cx));
        name_and_save(&view, cx, "my web");
        assert!(
            settled(cx, |cx| filter_text(&view, cx) == (Some("my web".into()), "#web".into())),
            "{:?}",
            filter_text(&view, cx)
        );
        let raw = std::fs::read_to_string(vault.0.join("views.yml")).unwrap();
        assert_eq!(raw, "views:\n  - name: my web\n    show: \"#web\"\n    boards: [b]\n");
        assert!(view.read_with(cx, |view, _| view.saving().is_none()));
    }

    #[gpui::test]
    fn a_filter_saved_for_every_board_names_none_and_escape_saves_nothing(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed(cx, &vault);
        view.update(cx, |view, cx| view.tick(&Offered::Person(Person::NoOne), cx));
        view.update_in(cx, |view, window, cx| {
            view.start_saving(window, cx);
            window.focus(&view.focus, cx);
        });
        cx.simulate_keystrokes("escape");
        drawn(cx);
        assert!(view.read_with(cx, |view, _| view.saving().is_none()), "left");
        assert_eq!(filter_text(&view, cx), (None, "@none".into()), "the filter kept");
        view.update_in(cx, |view, window, cx| view.start_saving(window, cx));
        view.update(cx, |view, cx| view.toggle_every_board(cx));
        name_and_save(&view, cx, "up for grabs");
        assert!(settled(cx, |cx| filter_text(&view, cx).0.as_deref() == Some("up for grabs")));
        let raw = std::fs::read_to_string(vault.0.join("views.yml")).unwrap();
        assert_eq!(raw, "views:\n  - name: up for grabs\n    show: \"@none\"\n");
    }

    #[gpui::test]
    fn return_opens_command_delete_deletes_and_the_first_arrow_goes_to_what_you_opened(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed(cx, &vault);
        let said = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let (opened, deleted) = (said.clone(), said.clone());
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, open: &OpenTask, _| opened.borrow_mut().push(format!("open {}", open.0)))
                .detach();
            cx.subscribe(&view, move |_, delete: &DeleteTask, _| {
                deleted.borrow_mut().push(format!("delete {}", delete.0))
            })
            .detach();
        });
        cx.simulate_keystrokes("enter cmd-backspace");
        assert!(said.borrow().is_empty(), "nothing selected, nothing done");
        let row = bounds(cx, "row-export-md").center();
        cx.simulate_click(row, gpui::Modifiers::default());
        cx.simulate_keystrokes("down");
        assert_eq!(selected(&view, cx).as_deref(), Some("export-md"), "where you were");
        cx.simulate_keystrokes("enter cmd-backspace");
        assert_eq!(*said.borrow(), ["open export-md", "open export-md", "delete export-md"]);
    }

    /// A board with an empty column (`qa`), its keys bound and text fields working, and what it
    /// asks of the workspace, said.
    fn with_qa<'a>(
        cx: &'a mut TestAppContext,
        vault: &TempDir,
    ) -> (Entity<BoardView>, Rc<RefCell<Vec<String>>>, &'a mut VisualTestContext) {
        cx.update(gpui_base::init);
        let config = "columns: [todo, in-progress, review, qa, done]\nhooks:\n  on_status:\n    in-progress: [a, b]\n";
        std::fs::write(vault.0.join("boards/b/board.yml"), config).unwrap();
        let (view, cx) = keyed(cx, vault);
        let said = Rc::new(RefCell::new(Vec::new()));
        let (renamed, deleted, edited) = (said.clone(), said.clone(), said.clone());
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &RenameColumn, _| {
                renamed.borrow_mut().push(format!("rename {} to {}", event.from, event.to))
            })
            .detach();
            cx.subscribe(&view, move |_, event: &DeleteColumn, _| {
                deleted.borrow_mut().push(format!("delete {}", event.0))
            })
            .detach();
            cx.subscribe(&view, move |_, event: &EditBoardFile, _| {
                edited.borrow_mut().push(format!("edit {}", event.0))
            })
            .detach();
        });
        let laid = said.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &SetLayout, _| {
                let layout = event.layout.map_or("none", |layout| layout.name());
                laid.borrow_mut().push(format!("lay out {} as {layout}", event.column))
            })
            .detach();
            let stated = said.clone();
            cx.subscribe(&view, move |_, event: &SetState, _| {
                stated.borrow_mut().push(format!("state of {} is {}", event.column, event.state.name()))
            })
            .detach();
        });
        (view, said, cx)
    }

    #[gpui::test]
    fn a_column_s_menu_says_and_sets_its_state_beside_layout(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (_view, said, cx) = with_qa(cx, &vault);
        click(cx, "column-more-4");
        let (layout, state) = (bounds(cx, "column-menu-Layout for tasks here"), bounds(cx, "column-menu-State"));
        assert_eq!(state.top(), layout.bottom(), "after Layout for tasks here");
        cx.simulate_mouse_move(state.center(), None, gpui::Modifiers::default());
        drawn(cx);
        let first = bounds(cx, "column-state-not-started");
        assert_eq!(first.top(), state.top(), "its four beside it, level with it");
        assert!(cx.debug_bounds("column-layouts").is_none(), "one submenu at a time");
        assert!(cx.debug_bounds("column-state-done-current").is_some(), "done, the last column: current");
        click(cx, "column-state-canceled");
        assert_eq!(*said.borrow(), ["state of done is canceled"]);
        assert!(cx.debug_bounds("column-menu").is_none(), "a choice closes it");
    }

    #[gpui::test]
    fn a_column_s_menu_says_and_sets_the_layout_tasks_land_in(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, said, cx) = with_qa(cx, &vault);
        click(cx, "column-more-2");
        assert!(cx.debug_bounds("column-menu-Layout for tasks here").is_some());
        let said_of = |cx: &mut VisualTestContext, at| view.read_with(cx, |view, cx| view.layout_words(at, cx));
        assert_eq!(said_of(cx, 2), "none", "none until board.yml says, whatever the column's name");
        let item = bounds(cx, "column-menu-Layout for tasks here").center();
        cx.simulate_mouse_move(item, None, gpui::Modifiers::default());
        drawn(cx);
        assert!(cx.debug_bounds("column-layouts").is_some(), "its choices beside");
        click(cx, "column-layout-agent-task");
        assert_eq!(*said.borrow(), ["lay out review as agent-task"]);
        assert!(cx.debug_bounds("column-menu").is_none(), "a choice closes it");
        click(cx, "column-more-0");
        assert_eq!(said_of(cx, 0), "none");
        let item = bounds(cx, "column-menu-Layout for tasks here").center();
        cx.simulate_mouse_move(item, None, gpui::Modifiers::default());
        drawn(cx);
        click(cx, "column-layout-none");
        assert_eq!(*said.borrow(), ["lay out review as agent-task", "lay out todo as none"]);
    }

    #[gpui::test]
    fn the_only_done_column_stays_wherever_it_sits_and_a_canceled_one_after_it_can_go(cx: &mut TestAppContext) {
        let vault = TempDir::vault(&[("boards/b/board.yml", "columns: [todo, done, canceled]\n")]);
        let (_view, cx) = board(cx, &vault, 900.);
        click(cx, "column-more-2");
        assert!(cx.debug_bounds("column-menu-Delete column").is_some(), "canceled, though last");
        cx.simulate_keystrokes("escape");
        drawn(cx);
        click(cx, "column-more-1");
        assert!(cx.debug_bounds("column-menu-Delete column").is_none(), "the board's only done column");
    }

    #[gpui::test]
    fn a_column_s_menu_opens_under_its_dots_as_drawn(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, said, cx) = with_qa(cx, &vault);
        click(cx, "column-more-1");
        let (menu, column) = (bounds(cx, "column-menu"), bounds(cx, "column-1"));
        assert_eq!(menu.size.width, px(layout::COLUMN_MENU_WIDTH));
        assert_eq!((menu.right(), menu.top()), (column.right(), column.top() + px(layout::COLUMN_MENU_TOP)));
        assert!(cx.debug_bounds("column-menu-Rename").is_some());
        assert_eq!(view.read_with(cx, |view, cx| view.hooks_of(1, cx)), 2, "said at its right: 2 hooks");
        click(cx, "column-menu-Edit board.yml");
        assert_eq!(said.borrow_mut().drain(..).collect::<Vec<_>>(), ["edit b"], "its board's file, to edit");
        click(cx, "column-more-1");
        // A column with a task: deleted once it is moved, not before.
        click(cx, "column-menu-Delete column");
        assert!(said.borrow().is_empty(), "dimmed: nothing asked");
        cx.simulate_keystrokes("escape");
        drawn(cx);
        assert!(cx.debug_bounds("column-menu").is_none(), "escape closes it");
        click(cx, "column-more-4");
        assert!(cx.debug_bounds("column-menu-Delete column").is_none(), "the board's only done column stays");
        let elsewhere = bounds(cx, "column-header-0").center();
        cx.simulate_click(elsewhere, gpui::Modifiers::default());
        drawn(cx);
        assert!(cx.debug_bounds("column-menu").is_none(), "a click elsewhere closes it");
        click(cx, "column-more-3");
        click(cx, "column-menu-Delete column");
        assert_eq!(*said.borrow(), ["delete qa"]);
        assert!(cx.debug_bounds("column-menu").is_none(), "a choice closes it");
    }

    #[gpui::test]
    fn a_column_is_renamed_in_its_header(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (_view, said, cx) = with_qa(cx, &vault);
        click(cx, "column-more-1");
        click(cx, "column-menu-Rename");
        let field = cx.debug_bounds("column-rename-field").expect("its name a field, in place");
        assert!(field.size.width > px(0.), "a field you can see, to type in: {field:?}");
        cx.simulate_keystrokes("cmd-a");
        cx.simulate_input("doing");
        cx.simulate_keystrokes("escape");
        drawn(cx);
        assert!(cx.debug_bounds("column-rename-field").is_none() && said.borrow().is_empty(), "escape leaves it");
        click(cx, "column-more-1");
        click(cx, "column-menu-Rename");
        cx.simulate_keystrokes("enter");
        drawn(cx);
        assert!(said.borrow().is_empty(), "its own name kept: nothing to do");
        click(cx, "column-more-1");
        click(cx, "column-menu-Rename");
        cx.simulate_keystrokes("cmd-a");
        cx.simulate_input("doing");
        cx.simulate_keystrokes("enter");
        drawn(cx);
        assert_eq!(*said.borrow(), ["rename in-progress to doing"]);
        assert!(cx.debug_bounds("column-rename-field").is_none());
    }

    /// A right-click at `at`.
    fn right_click(cx: &mut VisualTestContext, at: gpui::Point<Pixels>) {
        cx.simulate_mouse_down(at, gpui::MouseButton::Right, gpui::Modifiers::default());
        cx.simulate_mouse_up(at, gpui::MouseButton::Right, gpui::Modifiers::default());
        drawn(cx);
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let at = bounds(cx, selector).center();
        cx.simulate_click(at, gpui::Modifiers::default());
        drawn(cx);
    }

    #[gpui::test]
    fn a_right_click_selects_the_row_and_opens_its_menu_at_the_pointer(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed(cx, &vault);
        let at = bounds(cx, "row-export-md").center();
        right_click(cx, at);
        assert_eq!(selected(&view, cx).as_deref(), Some("export-md"), "the menu's task, ringed");
        let menu = bounds(cx, "task-menu");
        // At the pointer, to the pixel (it is placed on whole pixels).
        let off = (menu.origin.x - at.x).abs().max((menu.origin.y - at.y).abs());
        assert!(off <= px(1.), "{:?} for a click at {at:?}", menu.origin);
        assert_eq!(menu.size.width, px(layout::TASK_MENU_WIDTH));
        assert!(cx.debug_bounds("task-menu-move").is_none(), "Move to opens when the pointer is on it");
        assert!(cx.debug_bounds("row-tip-export-md").is_none(), "its menu over it: no tip under it");
        cx.simulate_keystrokes("escape");
        drawn(cx);
        assert!(cx.debug_bounds("task-menu").is_none(), "escape closes it");
        assert_eq!(selected(&view, cx).as_deref(), Some("export-md"), "and keeps the selection");
        cx.executor().advance_clock(crate::hints::DELAY);
        drawn(cx);
        assert!(cx.debug_bounds("row-tip-export-md").is_none(), "selected, menu closed: still no tip");
        cx.simulate_keystrokes("escape");
        assert_eq!(selected(&view, cx), None, "the next one lets go of it");
        // A click elsewhere closes it too.
        right_click(cx, at);
        let elsewhere = bounds(cx, "column-header-3").center();
        cx.simulate_click(elsewhere, gpui::Modifiers::default());
        drawn(cx);
        assert!(cx.debug_bounds("task-menu").is_none());
    }

    #[gpui::test]
    fn the_menu_opens_moves_and_deletes_its_task(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed(cx, &vault);
        let said = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let (opened, deleted) = (said.clone(), said.clone());
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, open: &OpenTask, _| opened.borrow_mut().push(format!("open {}", open.0)))
                .detach();
            cx.subscribe(&view, move |_, delete: &DeleteTask, _| {
                deleted.borrow_mut().push(format!("delete {}", delete.0))
            })
            .detach();
        });
        let row = bounds(cx, "row-export-md").center();
        right_click(cx, row);
        click(cx, "task-menu-Open");
        assert!(cx.debug_bounds("task-menu").is_none(), "a choice closes it");
        right_click(cx, row);
        let move_to = bounds(cx, "task-menu-Move to").center();
        cx.simulate_mouse_move(move_to, None, gpui::Modifiers::default());
        drawn(cx);
        let submenu = bounds(cx, "task-menu-move");
        let menu = bounds(cx, "task-menu");
        assert_eq!(submenu.size.width, px(layout::TASK_SUBMENU_WIDTH));
        assert!(submenu.left() >= menu.right() - px(layout::HAIRLINE), "beside it");
        assert_eq!(submenu.top(), bounds(cx, "task-menu-Move to").top() - px(layout::MENU_PAD + layout::HAIRLINE));
        // Its own column cannot be chosen.
        let current = bounds(cx, "task-menu-column-todo").center();
        cx.simulate_mouse_move(current, None, gpui::Modifiers::default());
        cx.simulate_click(current, gpui::Modifiers::default());
        drawn(cx);
        assert_eq!(status(&view, cx, "export-md").as_deref(), Some("todo"));
        let review = bounds(cx, "task-menu-column-review").center();
        cx.simulate_mouse_move(review, None, gpui::Modifiers::default());
        cx.simulate_click(review, gpui::Modifiers::default());
        drawn(cx);
        assert_eq!(status(&view, cx, "export-md").as_deref(), Some("review"), "moved, one line written");
        assert!(cx.debug_bounds("task-menu").is_none());
        assert_eq!(selected(&view, cx).as_deref(), Some("export-md"), "still selected, in its new column");
        let row = bounds(cx, "row-export-md").center();
        right_click(cx, row);
        click(cx, "task-menu-Delete task");
        assert_eq!(*said.borrow(), ["open export-md", "delete export-md"]);
        assert!(settled(cx, |_| {
            std::fs::read_to_string(vault.0.join("boards/b/export-md.md")).unwrap().contains("status: review")
        }));
    }

    #[gpui::test]
    fn option_arrows_move_the_selected_task_and_it_stays_selected(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed(cx, &vault);
        cx.simulate_keystrokes("down right");
        assert_eq!(selected(&view, cx).as_deref(), Some("drag-cards"));
        // Under the pointer is another row: the selection wins.
        let row = bounds(cx, "row-pane-layout").center();
        cx.simulate_mouse_move(row, None, gpui::Modifiers::default());
        cx.simulate_keystrokes("alt-right alt-right");
        drawn(cx);
        assert_eq!(status(&view, cx, "drag-cards").as_deref(), Some("done"));
        assert_eq!(status(&view, cx, "pane-layout").as_deref(), Some("review"));
        assert_eq!(selected(&view, cx).as_deref(), Some("drag-cards"));
        assert!(settled(cx, |_| {
            std::fs::read_to_string(vault.0.join("boards/b/drag-cards.md")).unwrap().contains("status: done")
        }));
    }

    #[gpui::test]
    fn a_selected_task_that_goes_hands_the_selection_to_the_next(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed(cx, &vault);
        cx.simulate_keystrokes("down");
        let (first, second) =
            view.read_with(cx, |view, _| (view.columns[0].rows[0].id.clone(), view.columns[0].rows[1].id.clone()));
        vault.remove(&format!("boards/b/{first}.md"));
        cx.run_until_parked();
        assert_eq!(selected(&view, cx).as_deref(), Some(second.as_str()));
    }

    #[gpui::test]
    fn option_arrows_move_the_task_under_the_pointer(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = board(cx, &vault, 1400.);
        cx.update(|window, cx| {
            window.focus(&view.focus_handle(cx), cx);
            let bindings = crate::keymap::key_bindings(crate::command_action, cx);
            cx.bind_keys(bindings);
        });
        cx.simulate_keystrokes("alt-right");
        assert_eq!(status(&view, cx, "drag-cards").as_deref(), Some("in-progress"), "no row under the pointer");
        let row = bounds(cx, "row-drag-cards");
        cx.simulate_mouse_move(row.center(), None, gpui::Modifiers::default());
        cx.simulate_keystrokes("alt-right");
        assert_eq!(status(&view, cx, "drag-cards").as_deref(), Some("review"));
        cx.simulate_keystrokes("alt-left alt-left");
        assert_eq!(status(&view, cx, "drag-cards").as_deref(), Some("todo"), "the row follows the task");
        cx.simulate_keystrokes("alt-left");
        assert_eq!(status(&view, cx, "drag-cards").as_deref(), Some("todo"), "the first column is the edge");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let other = bounds(cx, "row-pane-layout");
        cx.simulate_mouse_move(other.center(), None, gpui::Modifiers::default());
        cx.simulate_keystrokes("alt-right");
        assert_eq!(status(&view, cx, "pane-layout").as_deref(), Some("done"), "the pointer moved: its row now");
        assert_eq!(status(&view, cx, "drag-cards").as_deref(), Some("todo"));
        assert!(settled(cx, |_| {
            std::fs::read_to_string(vault.0.join("boards/b/drag-cards.md")).unwrap().contains("status: todo")
        }));
    }

    /// Presses on a row, drags it over a column, and lets go there (or not, if `escape` first).
    fn drag(cx: &mut VisualTestContext, row: &'static str, to: &'static str, escape: bool) {
        use gpui::{Modifiers, MouseButton};
        let (from, to) = (bounds(cx, row).center(), bounds(cx, to).center());
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        for step in 1..=4 {
            let at = from + (to - from) * (step as f32 / 4.);
            cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        if escape {
            cx.simulate_keystrokes("escape");
        }
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    #[gpui::test]
    fn a_task_dragged_to_another_column_moves_there(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = board(cx, &vault, 1400.);
        drag(cx, "row-drag-cards", "column-2", false);
        assert_eq!(status(&view, cx, "drag-cards").as_deref(), Some("review"));
        assert!(view.read_with(cx, |view, _| view.dragging.is_none()), "the drag is over");
        let file = vault.0.join("boards/b/drag-cards.md");
        assert!(settled(cx, |_| std::fs::read_to_string(&file).unwrap().contains("status: review")));
    }

    #[gpui::test]
    fn a_task_with_no_status_is_dragged_out_of_no_status_and_none_into_it(cx: &mut TestAppContext) {
        let vault = TempDir::vault(&[
            ("boards/b/drag-cards.md", "---\nstatus: todo\n---\n# Drag cards\n"),
            ("boards/b/notes.md", "# Notes\n\nNo frontmatter.\n"),
        ]);
        let (view, cx) = board(cx, &vault, 1400.);
        let first = view.read_with(cx, |view, _| view.columns[0].name.clone());
        assert_eq!(first, oyez_core::vault::NO_STATUS);
        assert!(cx.debug_bounds("column-more-0").is_none() && cx.debug_bounds("column-new-task-0").is_none());
        assert!(cx.debug_bounds("column-more-1").is_some(), "todo's, as before");
        drag(cx, "row-drag-cards", "column-0", false);
        assert_eq!(status(&view, cx, "drag-cards").as_deref(), Some("todo"), "none is put in no status");
        drag(cx, "row-notes", "column-1", false);
        let file = vault.0.join("boards/b/notes.md");
        let written = settled(cx, |_| {
            std::fs::read_to_string(&file).unwrap() == "---\nstatus: todo\n---\n# Notes\n\nNo frontmatter.\n"
        });
        assert!(written, "its status written at its top, the rest as it was: {:?}", std::fs::read_to_string(&file));
    }

    #[gpui::test]
    fn escape_cancels_a_drag(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton};
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed(cx, &vault);
        let (from, to) = (bounds(cx, "row-drag-cards").center(), bounds(cx, "column-2").center());
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(from + (to - from) * 0.5, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.update(|_, cx| cx.has_active_drag()), "dragging");
        cx.simulate_keystrokes("escape");
        assert!(!cx.update(|_, cx| cx.has_active_drag()), "Escape let go of it");
        assert!(view.read_with(cx, |view, _| view.dragging.is_none()), "and the row is no longer veiled");
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(status(&view, cx, "drag-cards").as_deref(), Some("in-progress"), "nothing moved");
    }

    #[gpui::test]
    fn the_dragged_row_is_veiled_while_it_is_dragged(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton};
        let vault = TempDir::vault(FILES);
        let (_, cx) = board(cx, &vault, 1400.);
        let (from, to) = (bounds(cx, "row-drag-cards").center(), bounds(cx, "column-2").center());
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(from + (to - from) * 0.5, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("veil-drag-cards").is_some());
        assert!(cx.debug_bounds("veil-export-md").is_none(), "only the dragged row");
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("veil-drag-cards").is_none());
    }

    #[gpui::test]
    fn our_own_write_coming_back_redraws_nothing(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = board(cx, &vault, 1400.);
        let id = oyez_core::task::TaskId::parse("drag-cards").unwrap();
        let model = view.read_with(cx, |view, _| view.model.clone());
        model.update(cx, |model, cx| model.move_task(&id, "review", cx));
        let file = vault.0.join("boards/b/drag-cards.md");
        assert!(settled(cx, |_| std::fs::read_to_string(&file).unwrap().contains("status: review")));
        cx.run_until_parked();
        let redraws = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = redraws.clone();
        let _watch = cx.update(|_, cx| cx.observe(&view, move |_, _| count.set(count.get() + 1)));
        // The watcher reports the write a few milliseconds later; the board is already as it says.
        crate::watch::changed(&file);
        cx.run_until_parked();
        assert_eq!(redraws.get(), 0, "the board was already as the file says");
    }

    #[gpui::test]
    fn narrow_columns_keep_their_width_and_the_board_scrolls_sideways(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (_, cx) = board(cx, &vault, 600.);
        assert_eq!(bounds(cx, "column-0").size.width, px(layout::COLUMN_MIN_WIDTH));
        assert!(bounds(cx, "column-3").right() > px(600.));
    }

    /// A trackpad's swipe of `delta` at `at`, one event, drawn.
    fn swiped(cx: &mut VisualTestContext, at: gpui::Point<Pixels>, delta: gpui::Point<Pixels>) {
        cx.simulate_event(gpui::ScrollEvent {
            position: at,
            delta: gpui::ScrollDelta::Pixels(delta),
            touch_phase: gpui::TouchPhase::Moved,
            ..Default::default()
        });
        drawn(cx);
    }

    #[gpui::test]
    fn a_sideways_swipe_scrolls_the_board_over_a_card_a_header_or_a_gap(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (_, cx) = board(cx, &vault, 600.);
        let gap = gpui::point(bounds(cx, "column-1").right() + px(layout::COLUMN_GAP / 2.), px(300.));
        for at in [bounds(cx, "row-shortcuts").center(), bounds(cx, "column-header-1").center(), gap] {
            let before = bounds(cx, "column-3").left();
            swiped(cx, at, gpui::point(px(-40.), px(0.)));
            assert_eq!(bounds(cx, "column-3").left(), before - px(40.), "swiped at {at:?}");
        }
    }

    /// FILES, its first column holding 40 more tasks than fit.
    fn tall() -> TempDir {
        let vault = TempDir::vault(FILES);
        for n in 0..40 {
            std::fs::write(vault.0.join(format!("boards/b/t{n:02}.md")), format!("---\nstatus: todo\n---\n# T{n}\n"))
                .unwrap();
        }
        vault
    }

    #[gpui::test]
    fn an_up_down_swipe_over_a_column_moves_that_column_not_the_board(cx: &mut TestAppContext) {
        let vault = tall();
        let (view, cx) = board(cx, &vault, 600.);
        let at = bounds(cx, "column-0").center();
        let before = bounds(cx, "column-3").left();
        swiped(cx, at, gpui::point(px(0.), px(-40.)));
        assert_eq!(bounds(cx, "column-3").left(), before, "the board stays");
        let top = view.read_with(cx, |view, _| view.lists[0].logical_scroll_top());
        assert!(top.item_ix > 0 || top.offset_in_item > px(0.), "the column moved: {top:?}");
    }

    #[gpui::test]
    fn a_diagonal_swipe_moves_only_along_its_dominant_axis(cx: &mut TestAppContext) {
        let vault = tall();
        let (view, cx) = board(cx, &vault, 600.);
        let at = bounds(cx, "column-0").center();
        let before = bounds(cx, "column-3").left();
        for _ in 0..3 {
            swiped(cx, at, gpui::point(px(-30.), px(-12.)));
        }
        assert_eq!(bounds(cx, "column-3").left(), before - px(90.), "the board moved");
        let top = view.read_with(cx, |view, _| view.lists[0].logical_scroll_top());
        assert_eq!((top.item_ix, top.offset_in_item), (0, px(0.)), "the column did not");
    }

    #[gpui::test]
    fn shift_and_the_wheel_scroll_the_board_sideways(cx: &mut TestAppContext) {
        let vault = tall();
        let (view, cx) = board(cx, &vault, 600.);
        let at = bounds(cx, "column-0").center();
        let before = bounds(cx, "column-3").left();
        cx.simulate_event(gpui::ScrollEvent {
            position: at,
            delta: gpui::ScrollDelta::Lines(gpui::point(0., -2.)),
            modifiers: gpui::Modifiers::shift(),
            ..Default::default()
        });
        drawn(cx);
        assert!(bounds(cx, "column-3").left() < before, "the board moved");
        let top = view.read_with(cx, |view, _| view.lists[0].logical_scroll_top());
        assert_eq!((top.item_ix, top.offset_in_item), (0, px(0.)), "the column did not");
    }

    #[test]
    fn a_wheel_s_notch_goes_its_larger_way_and_with_shift_sideways() {
        let notch = |x: f32, y: f32, shift: bool| {
            let modifiers = gpui::Modifiers { shift, ..Default::default() };
            let delta = gpui::ScrollDelta::Lines(gpui::point(x, y));
            let event = ScrollEvent { delta, modifiers, ..Default::default() };
            sideways(&event, px(20.), &mut OngoingScroll::default())
        };
        assert_eq!(notch(0., -1., false), px(0.), "up-down: the column's");
        assert_eq!(notch(0., -1., true), px(-20.), "with shift: sideways");
        assert_eq!(notch(-1., 0., false), px(-20.), "a tilted wheel: sideways");
    }

    #[gpui::test]
    fn an_arrow_into_a_column_out_of_view_brings_it_into_view(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = keyed_at(cx, &vault, 600.);
        let shown = bounds(cx, "board-scroll");
        assert!(bounds(cx, "column-3").right() > shown.right(), "out of view to begin with");
        cx.simulate_keystrokes("down right right right");
        drawn(cx);
        assert_eq!(selected(&view, cx).as_deref(), Some("pty-resize"));
        let outset = px(layout::ROW_RING_REACH);
        assert_eq!(bounds(cx, "column-3").right() + outset, shown.right(), "its ring whole at the right edge");
        cx.simulate_keystrokes("cmd-left");
        drawn(cx);
        assert_eq!(bounds(cx, "column-0").left() - outset, shown.left(), "back to the first");
    }

    #[test]
    fn a_column_is_revealed_by_the_least_scroll_its_left_edge_first() {
        let shown = (px(0.), px(600.));
        assert_eq!(revealed(px(-50.), shown, (px(100.), px(320.))), px(-50.), "in view: as it is");
        assert_eq!(revealed(px(0.), shown, (px(500.), px(720.))), px(-120.), "past the right: its right edge in");
        assert_eq!(revealed(px(-300.), shown, (px(-40.), px(180.))), px(-260.), "past the left: its left edge in");
        assert_eq!(revealed(px(0.), (px(0.), px(200.)), (px(300.), px(520.))), px(-300.), "wider: its left edge");
    }

    #[gpui::test]
    fn a_card_held_near_the_board_s_edge_scrolls_it_to_a_column_out_of_view(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton};
        let vault = TempDir::vault(FILES);
        let (view, cx) = board(cx, &vault, 600.);
        let shown = bounds(cx, "board-scroll");
        let from = bounds(cx, "row-shortcuts").center();
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        let edge = gpui::point(shown.right() - px(layout::HAIRLINE * 4.), from.y);
        cx.simulate_mouse_move(edge, MouseButton::Left, Modifiers::default());
        drawn(cx);
        // Held still at the edge, frame after frame, until the last column is in view.
        let mut frames = 0;
        while bounds(cx, "column-3").right() > shown.right() && frames < 300 {
            cx.executor().advance_clock(std::time::Duration::from_millis(16));
            cx.update(|window, cx| window.simulate_next_frame(cx));
            drawn(cx);
            frames += 1;
        }
        assert!(bounds(cx, "column-3").right() <= shown.right(), "in view after {frames} frames");
        let to = bounds(cx, "column-3").center();
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(status(&view, cx, "shortcuts").as_deref(), Some("done"), "dropped into it");
    }

    #[test]
    fn a_dragged_card_scrolls_the_board_faster_the_nearer_its_edge() {
        let (shown, zone, speed) = ((px(100.), px(700.)), layout::EDGE_SCROLL_ZONE, motion::EDGE_SCROLL_SPEED);
        assert_eq!(edge_speed(px(400.), shown), 0., "away from the edges");
        assert_eq!(edge_speed(px(700.), shown), -speed, "at the right edge: full speed, toward the right");
        assert_eq!(edge_speed(px(760.), shown), -speed, "past it: no faster");
        assert_eq!(edge_speed(px(700. - zone / 2.), shown), -speed / 2., "half in: half");
        assert_eq!(edge_speed(px(100.), shown), speed, "at the left edge: toward the left");
        assert_eq!(edge_speed(px(100. + zone), shown), 0., "the zone's inner edge");
    }

    #[gpui::test]
    fn another_board_shows_from_its_first_column(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (view, cx) = board(cx, &vault, 600.);
        let at = bounds(cx, "column-0").center();
        let first = bounds(cx, "column-0").left();
        swiped(cx, at, gpui::point(px(-100.), px(0.)));
        assert_eq!(bounds(cx, "column-0").left(), first - px(100.));
        view.update(cx, |view, cx| view.open("other", cx));
        drawn(cx);
        assert_eq!(bounds(cx, "column-0").left(), first, "the other board from its first column");
    }

    #[gpui::test]
    fn the_board_scrolls_no_further_than_its_last_column_however_the_window_is_resized(cx: &mut TestAppContext) {
        let vault = TempDir::vault(FILES);
        let (_, cx) = board(cx, &vault, 600.);
        let outset = px(layout::ROW_RING_REACH);
        let at = bounds(cx, "column-0").center();
        swiped(cx, at, gpui::point(px(-5000.), px(0.)));
        assert_eq!(
            bounds(cx, "column-3").right() + outset,
            bounds(cx, "board-scroll").right(),
            "the last column at the edge"
        );
        cx.simulate_resize(size(px(800.), px(700.)));
        drawn(cx);
        assert_eq!(
            bounds(cx, "column-3").right() + outset,
            bounds(cx, "board-scroll").right(),
            "wider: still, no gap after it"
        );
        cx.simulate_resize(size(px(1400.), px(700.)));
        drawn(cx);
        assert_eq!(
            bounds(cx, "column-0").left() - outset,
            bounds(cx, "board-scroll").left(),
            "all fit: from the first"
        );
    }
}
