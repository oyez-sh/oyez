//! One check at a time on a Mac (`cargo xtask check`): the turn, held on a real file.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use xtask::check::take_turn;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("oyez-xtask-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_second_check_says_whose_turn_it_is_and_runs_once_the_first_ends() {
    let dir = TempDir::new("turn");
    // Its folder not there yet: made.
    let lock = dir.0.join("Library/Caches/oyez/check.lock");
    let first = take_turn(&lock, "fix-auth's check", |_| panic!("no check to wait for")).unwrap();
    let (said, heard) = mpsc::channel();
    let second = {
        let lock = lock.clone();
        std::thread::spawn(move || take_turn(&lock, "the check in /w", |holder| said.send(holder.to_string()).unwrap()))
    };
    assert_eq!(heard.recv_timeout(Duration::from_secs(30)).unwrap(), "fix-auth's check");
    std::thread::sleep(Duration::from_millis(200));
    assert!(!second.is_finished(), "it waits while the first runs");
    drop(first);
    let turn = second.join().unwrap().unwrap();
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), "the check in /w", "whose turn it is now");
    drop(turn);
    take_turn(&lock, "fix-auth's check", |_| panic!("its turn ended with it")).unwrap();
}
