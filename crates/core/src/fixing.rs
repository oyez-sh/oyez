//! A failed move's notice as it follows the failure to its end (`oyez-notice`, "A failure, fixed
//! for you"): the failure, its agent on it once sent, the move again, the task landed. Every state
//! has one shape: what is happening, then in grey the task and what failed, then at most one
//! thing to do (the app's).

use std::time::Duration;

/// Where a failed move stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Stopped by a hook, not sent to its agent.
    Failed,
    /// Sent to its agent, not moved since.
    OnIt,
    /// Moved again, its hooks running: `hook`, the one running now.
    Retrying { hook: Option<String> },
    /// Landed: every hook passed, `took` after it first failed.
    Landed { took: Duration },
}

impl Stage {
    /// Which state it is, whatever it says in it: a notice turning to another fades its words in,
    /// and not as the hook it runs changes.
    pub fn name(&self) -> &'static str {
        match self {
            Stage::Failed => "failed",
            Stage::OnIt => "on-it",
            Stage::Retrying { .. } => "retrying",
            Stage::Landed { .. } => "landed",
        }
    }
}

/// A failed move, as its notice says it.
#[derive(Clone, Debug, Default)]
pub struct Fix {
    /// Which failure it is, from its first stop to its landing: what a notice closed is.
    pub id: u64,
    pub task: String,
    /// The column it was moved to.
    pub to: String,
    /// Whether the failure took it back (`Not moved to done:`) or left it there (`In done:`).
    pub back: bool,
    /// What failed, briefly (`check failed`, `moving::failed_briefly`).
    pub failed: String,
    /// How many times in a row: 2 says `twice`.
    pub failures: u32,
    /// What the output said failed, in its own words (`1 test failed`, `results::failed_tests`).
    pub said: Option<String>,
    /// The agent it was sent to, by its tab's name.
    pub agent: Option<String>,
    /// Whether its agent made the move again (else you did).
    pub by_agent: bool,
}

/// A notice's two lines: its words, and what is only so, in grey, under them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub words: String,
    pub sub: Option<String>,
}

/// What `fix`'s notice says at `stage`.
pub fn said(fix: &Fix, stage: &Stage) -> Said {
    let task = fix.task.as_str();
    let after =
        |part: Option<&str>| Some(part.map_or_else(|| task.to_string(), |part| format!("{task} \u{b7} {part}")));
    match (stage, fix.agent.as_deref()) {
        (Stage::Failed, _) | (Stage::OnIt, None) => {
            let heading = crate::moving::failed_heading(&fix.to, fix.back);
            let times = match fix.failures {
                0 | 1 => String::new(),
                2 => " twice".to_string(),
                n => format!(" {n} times"),
            };
            Said { words: format!("{heading} {}{times}", fix.failed), sub: after(fix.said.as_deref()) }
        }
        (Stage::OnIt, Some(agent)) => Said { words: say!("{agent} is on it"), sub: after(Some(&fix.failed)) },
        (Stage::Retrying { hook }, agent) => {
            let words = match agent.filter(|_| fix.by_agent) {
                Some(agent) => say!("{agent} moved it to {} again", fix.to),
                None => say!("Moving to {} again", fix.to),
            };
            let running = hook.as_ref().map(|hook| format!("{hook} running"));
            Said { words, sub: after(running.as_deref()) }
        }
        (Stage::Landed { took }, agent) => {
            let by = agent.map(|agent| format!(" \u{b7} fixed by {agent}")).unwrap_or_default();
            let words = say!("{task} in {}{by} \u{b7} {}", fix.to, crate::date::short(*took));
            Said { words, sub: None }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix() -> Fix {
        Fix {
            id: 1,
            task: "pane-layout".into(),
            to: "done".into(),
            back: true,
            failed: "check failed".into(),
            failures: 1,
            said: Some("1 test failed".into()),
            agent: None,
            by_agent: false,
        }
    }

    fn lines(words: &str, sub: Option<&str>) -> Said {
        Said { words: words.into(), sub: sub.map(String::from) }
    }

    #[test]
    fn a_failure_says_what_failed_then_the_task_and_what_its_output_said() {
        let said = said(&fix(), &Stage::Failed);
        assert_eq!(said, lines("Not moved to done: check failed", Some("pane-layout \u{b7} 1 test failed")));
        let quiet = Fix { said: None, back: false, ..fix() };
        assert_eq!(super::said(&quiet, &Stage::Failed), lines("In done: check failed", Some("pane-layout")));
    }

    #[test]
    fn a_failure_again_says_how_many_times() {
        let twice = Fix { failures: 2, ..fix() };
        assert_eq!(said(&twice, &Stage::Failed).words, "Not moved to done: check failed twice");
        let thrice = Fix { failures: 3, ..fix() };
        assert_eq!(said(&thrice, &Stage::Failed).words, "Not moved to done: check failed 3 times");
    }

    #[test]
    fn sent_it_says_who_has_it() {
        let sent = Fix { agent: Some("pi".into()), ..fix() };
        assert_eq!(said(&sent, &Stage::OnIt), lines("pi is on it", Some("pane-layout \u{b7} check failed")));
    }

    #[test]
    fn moved_again_it_says_who_moved_it_and_the_hook_running() {
        let running = Stage::Retrying { hook: Some("check".into()) };
        let by_pi = Fix { agent: Some("pi".into()), by_agent: true, ..fix() };
        assert_eq!(
            said(&by_pi, &running),
            lines("pi moved it to done again", Some("pane-layout \u{b7} check running"))
        );
        // You moved it, sent to pi or not: it says no one.
        let by_you = Fix { agent: Some("pi".into()), by_agent: false, ..fix() };
        assert_eq!(said(&by_you, &Stage::Retrying { hook: None }), lines("Moving to done again", Some("pane-layout")));
    }

    #[test]
    fn landed_it_says_so_once_and_who_fixed_it() {
        let took = Duration::from_secs(130);
        let by_pi = Fix { agent: Some("pi".into()), ..fix() };
        assert_eq!(
            said(&by_pi, &Stage::Landed { took }),
            lines("pane-layout in done \u{b7} fixed by pi \u{b7} 2m", None)
        );
        assert_eq!(said(&fix(), &Stage::Landed { took }), lines("pane-layout in done \u{b7} 2m", None));
    }
}
