//! The vault's `views.yml`, read and written on disk (`docs/plans/board-views.md`).

mod common;

use std::fs;

use common::TempDir;
use oyez_core::views_file;

#[test]
fn no_file_is_no_views_and_a_view_saved_makes_it() {
    let vault = TempDir::new();
    assert!(views_file::load(&vault.0).unwrap().views.is_empty());
    views_file::add_view(&vault.0, "mine", "@me", None).unwrap();
    views_file::add_view(&vault.0, "web", "#web", Some("oyez")).unwrap();
    let raw = fs::read_to_string(vault.0.join("views.yml")).unwrap();
    assert_eq!(
        raw,
        "views:\n  - name: mine\n    show: \"@me\"\n  - name: web\n    show: \"#web\"\n    boards: [oyez]\n"
    );
    let names: Vec<String> = views_file::load(&vault.0).unwrap().on("tomo").map(|view| view.name.clone()).collect();
    assert_eq!(names, ["mine"]);
}

#[test]
fn a_board_renamed_follows_in_the_file_and_one_gone_is_said_with_its_line() {
    let vault = TempDir::new();
    vault.file("views.yml", "views:\n  - name: web\n    boards: [oyez]\n  - show: \"@me\"\n");
    views_file::rename_board(&vault.0, "oyez", "app").unwrap();
    assert_eq!(
        fs::read_to_string(vault.0.join("views.yml")).unwrap(),
        "views:\n  - name: web\n    boards: [app]\n  - show: \"@me\"\n"
    );
    views_file::rename_board(&vault.0, "nothing", "x").unwrap();
    assert!(views_file::problem(&vault.0, |board| board == "app").unwrap().message.starts_with("line 4: "));
    let gone = views_file::problem(&vault.0, |_| false).unwrap();
    assert_eq!(gone.path, std::path::PathBuf::from("views.yml"));
    assert!(gone.message.contains("line 2: the view `web` names `app`"), "{}", gone.message);
    let none = TempDir::new();
    assert_eq!(views_file::problem(&none.0, |_| true), None, "no file: nothing to say");
    views_file::rename_board(&none.0, "a", "b").unwrap();
    assert!(!none.0.join("views.yml").exists(), "nothing made for a rename");
}

#[test]
fn the_file_to_edit_is_made_saying_how_a_view_is_written_and_reads_as_no_views() {
    let vault = TempDir::new();
    let path = views_file::file_to_edit(&vault.0).unwrap();
    let made = fs::read_to_string(&path).unwrap();
    assert!(made.contains("show:"), "{made}");
    assert!(views_file::load(&vault.0).unwrap().views.is_empty());
    fs::write(&path, "views:\n  - name: kept\n").unwrap();
    views_file::file_to_edit(&vault.0).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "views:\n  - name: kept\n", "one there is left as it is");
}
