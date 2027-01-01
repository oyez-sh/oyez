//! The view each board was last shown in, this Mac's (`docs/plans/board-views.md`): a board opens
//! in it again, after a relaunch too. Saved in `.oyez/board-views.json`, never in the vault: the
//! views are everyone's, which one you look at is yours.

use std::io;
use std::path::Path;

use crate::json::Json;
use crate::state::{self, STATE_DIR, StateFileError};
use crate::task::is_slug;

/// The version this oyez writes, and the newest it reads.
pub const SCHEMA: i64 = 1;

const FILE: &str = "board-views.json";

/// Each board shown in a view, and the view's name; a board in none is not in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chosen(Vec<(String, String)>);

impl Chosen {
    /// The view `board` was last shown in.
    pub fn of(&self, board: &str) -> Option<&str> {
        self.0.iter().find(|(named, _)| named == board).map(|(_, view)| view.as_str())
    }

    /// `board` shown in `view`, or in none.
    pub fn set(&mut self, board: &str, view: Option<&str>) {
        self.0.retain(|(named, _)| named != board);
        if let Some(view) = view {
            self.0.push((board.to_string(), view.to_string()));
        }
    }

    /// Board `from` renamed `to`: its view goes with it.
    pub fn rename_board(&mut self, from: &str, to: &str) {
        for (board, _) in self.0.iter_mut().filter(|(board, _)| board == from) {
            *board = to.to_string();
        }
    }

    pub fn to_json(&self) -> Json {
        let boards = Json::Object(self.0.iter().map(|(board, view)| (board.clone(), Json::str(view))).collect());
        Json::object([("schema", Json::Int(SCHEMA)), ("boards", boards)])
    }

    /// Read back; an entry this version cannot read is skipped.
    pub fn from_json(json: &Json) -> Result<Chosen, StateFileError> {
        let schema = json
            .get("schema")
            .and_then(Json::as_i64)
            .ok_or_else(|| StateFileError::Invalid(say!("not the boards' views: no schema version")))?;
        if schema > SCHEMA {
            return Err(StateFileError::Newer(schema));
        }
        let boards = match json.get("boards") {
            Some(Json::Object(boards)) => boards.as_slice(),
            _ => &[],
        };
        let read = boards.iter().filter(|(board, _)| is_slug(board));
        Ok(Chosen(read.filter_map(|(board, view)| Some((board.clone(), view.as_str()?.to_string()))).collect()))
    }
}

/// Each board's view as last kept; none when none was ever chosen.
pub fn load(vault: &Path) -> Result<Chosen, StateFileError> {
    let text = match std::fs::read_to_string(vault.join(STATE_DIR).join(FILE)) {
        Ok(text) => text,
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {
            return Ok(Chosen::default());
        }
        Err(e) => return Err(StateFileError::Io(e)),
    };
    Chosen::from_json(&Json::parse(&text).map_err(StateFileError::Json)?)
}

/// Keeps `chosen`, atomically; never over one a newer oyez wrote.
pub fn save(vault: &Path, chosen: &Chosen) -> Result<(), StateFileError> {
    state::fresh_if_garbled(load(vault))?;
    let path = state::prepare(vault, Path::new(FILE)).map_err(StateFileError::Io)?;
    crate::fs::write_atomic(&path, format!("{}\n", chosen.to_json()).as_bytes()).map_err(StateFileError::Io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_board_keeps_its_view_until_another_or_none_is_chosen() {
        let mut chosen = Chosen::default();
        chosen.set("oyez", Some("mine"));
        chosen.set("tomo", Some("memory"));
        chosen.set("oyez", Some("web"));
        assert_eq!((chosen.of("oyez"), chosen.of("tomo"), chosen.of("site")), (Some("web"), Some("memory"), None));
        chosen.set("tomo", None);
        assert_eq!(chosen.of("tomo"), None);
        chosen.rename_board("oyez", "app");
        assert_eq!((chosen.of("app"), chosen.of("oyez")), (Some("web"), None));
    }

    #[test]
    fn views_chosen_round_trip_and_what_cannot_be_read_is_skipped() {
        let mut chosen = Chosen::default();
        chosen.set("oyez", Some("phase 5"));
        let text = chosen.to_json().to_string();
        assert_eq!(text, r#"{"schema":1,"boards":{"oyez":"phase 5"}}"#);
        assert_eq!(Chosen::from_json(&Json::parse(&text).unwrap()).unwrap(), chosen);
        let odd = Json::parse(r#"{"schema":1,"boards":{"../x":"a","tomo":7,"site":"web"}}"#).unwrap();
        assert_eq!(Chosen::from_json(&odd).unwrap().0, [("site".to_string(), "web".to_string())]);
        let newer = Json::parse(r#"{"schema":2,"boards":{}}"#).unwrap();
        assert!(matches!(Chosen::from_json(&newer), Err(StateFileError::Newer(2))));
    }
}
