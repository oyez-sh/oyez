//! Every task's own ports, kept in a real file and probed on real sockets.

mod common;

use std::path::Path;

use common::TempDir;
use oyez_core::ports::{self, BLOCK, FIRST, LAST};
use oyez_core::task::TaskId;

fn task(id: &str) -> TaskId {
    TaskId::parse(id).unwrap()
}

#[test]
fn a_task_keeps_its_block_across_reopening_and_a_finished_one_gives_it_back() {
    let dir = TempDir::new();
    let (file, vault) = (dir.0.join("support/ports.json"), Path::new("/v"));
    let given = ports::of_task(&file, vault, &task("fix-auth")).unwrap();
    assert!((FIRST..=LAST - BLOCK + 1).contains(&given), "{given}");
    assert_eq!(ports::of_task(&file, vault, &task("fix-auth")), Ok(given), "the same each time it opens");
    let other = ports::of_task(&file, vault, &task("drag-cards")).unwrap();
    assert!(other.abs_diff(given) >= BLOCK, "{given} and {other} apart");
    ports::give_back(&file, vault, |task| task != "fix-auth").unwrap();
    assert_eq!(ports::load(&file).unwrap().of(vault, &task("fix-auth")), None);
    assert_eq!(ports::load(&file).unwrap().of(vault, &task("drag-cards")), Some(other));
}

#[test]
fn a_garbled_file_starts_fresh_and_a_newer_oyez_s_is_left_alone() {
    let dir = TempDir::new();
    let garbled = dir.file("ports.json", "{ not json");
    assert!(ports::of_task(&garbled, Path::new("/v"), &task("a")).is_ok());
    assert!(std::fs::read_to_string(&garbled).unwrap().starts_with("{\"schema\":1"), "written fresh");
    let newer = dir.file("newer.json", "{\"schema\":9,\"tasks\":[]}\n");
    let said = ports::of_task(&newer, Path::new("/v"), &task("a")).unwrap_err();
    assert_eq!(
        said,
        "This task has no ports of its own, as oyez's ports.json could not be read: a newer oyez wrote it: update this one."
    );
    assert_eq!(std::fs::read_to_string(&newer).unwrap(), "{\"schema\":9,\"tasks\":[]}\n", "never written over");
}

#[test]
fn a_port_something_listens_on_is_in_use_on_either_loopback() {
    for address in ["127.0.0.1:0", "0.0.0.0:0", "[::1]:0", "[::]:0"] {
        let Ok(listener) = std::net::TcpListener::bind(address) else { continue };
        let port = listener.local_addr().unwrap().port();
        assert!(ports::in_use(port), "{address} on {port}");
        drop(listener);
        assert!(!ports::in_use(port), "{address}: free once it stops");
    }
}

#[test]
fn a_port_held_outside_the_task_is_said_with_what_holds_it() {
    // A block of oyez's own, from the top: the other tests here give from the bottom, probing as
    // they go, and a port probed at that moment is in use for it.
    let free = |start: &u16| (*start..start + BLOCK).all(|port| !ports::in_use(port));
    let port = (FIRST..LAST).step_by(BLOCK.into()).rev().find(free).unwrap();
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
    let elsewhere = TempDir::new();
    let said = ports::taken(port, &elsewhere.0).expect("said");
    assert!(said.starts_with(&format!("{port} is in use by ")) && said.ends_with(", outside this task"), "{said}");
    assert!(!said.contains("a program"), "lsof told its name: {said}");
    let here = std::env::current_dir().unwrap();
    assert_eq!(ports::taken(port, &here), None, "this test runs in it: the task's own");
    drop(listener);
    assert_eq!(ports::taken(port, &elsewhere.0), None, "nothing listens");
}
