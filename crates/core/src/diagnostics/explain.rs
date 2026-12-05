//! Plain reasons for a run that did not finish, for the GUI and CLI on this
//! computer only. They can quote game file names and engine messages, so the
//! shareable report never carries them.

use serde_json::Value;

const MESSAGE_CHARS: usize = 160;

fn text(event: &Value) -> String {
    let message = event["message"]
        .as_str()
        .or_else(|| event["context"]["message"].as_str())
        .unwrap_or_default();
    let message = message
        .split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let mut line = message.collect::<Vec<_>>().join(" — ");
    if let Some(path) = event["path"].as_str().filter(|path| !path.is_empty()) {
        if !line.contains(path) {
            line = format!("{line} {path}");
        }
    }
    let mut short: String = line.chars().take(MESSAGE_CHARS).collect();
    if short.len() < line.len() {
        short.push('…');
    }
    short
}

fn scene_name(event: &Value) -> Option<&str> {
    event["context"]["scene"]
        .as_str()
        .filter(|name| !name.is_empty())
}

fn place(map: Option<u64>, event: Option<u64>) -> String {
    match (map, event) {
        (Some(map), Some(event)) => format!("map {map} (event {event})"),
        (Some(map), None) => format!("map {map}"),
        _ => "a scene before the maps".into(),
    }
}

fn last_map(events: &[Value]) -> Option<u64> {
    events
        .iter()
        .rev()
        .find(|event| {
            event["kind"]
                .as_str()
                .is_some_and(|kind| kind.starts_with("explore-") && kind != "explore-alive")
                && event["context"]["map"].as_u64().is_some()
        })
        .and_then(|event| event["context"]["map"].as_u64())
}

/// Engine and resource errors in the order they happened, without repeats.
fn engine_errors(events: &[Value]) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for event in events {
        let error = match event["kind"].as_str() {
            Some("engine_error" | "error" | "node_exception" | "crash") => true,
            Some("resource") => true,
            Some("explore-error") => matches!(
                event["message"].as_str(),
                Some("Engine resource stopped the map" | "Engine scene update failed")
            ),
            _ => false,
        };
        if !error {
            continue;
        }
        let line = text(event);
        if !line.is_empty() && !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines
}

fn title_line(events: &[Value], failed: bool) -> Option<String> {
    let direct = events.iter().find(|event| {
        event["kind"] == "explore-title"
            && event["message"] == "New game started directly"
            && event["context"]["why"] != "resume"
    });
    let stuck = events.iter().find(|event| {
        event["kind"] == "explore-error" && event["message"] == "First map did not start"
    });
    let scene = direct
        .and_then(scene_name)
        .or_else(|| stuck.and_then(scene_name));
    let label = scene.map_or("a custom title".to_owned(), |name| {
        if name == "Scene_Title" {
            "the standard title Scene_Title".to_owned()
        } else {
            format!("custom title {name}")
        }
    });
    match (direct.is_some(), failed) {
        (true, false) => Some(format!(
            "Stuck on the title screen ({label}). Started a new game directly."
        )),
        (true, true) => Some(format!(
            "Stuck on the title screen ({label}). Started a new game directly, but the first map did not start."
        )),
        (false, true) => Some(
            if stuck.is_some_and(|event| event["context"]["command"] == true) {
                format!("Stuck on the title screen ({label}). The new game command ran, but the first map did not start.")
            } else {
                format!("Stuck on the title screen ({label}). No way to start a new game was found.")
            },
        ),
        (false, false) => None,
    }
}

/// One plain line for the status, then key details. Empty for a full run
/// with nothing worth noting.
pub(crate) fn reasons(status: &str, events: &[Value]) -> Vec<String> {
    let mut lines = Vec::new();
    let freezes: Vec<&Value> = events
        .iter()
        .filter(|event| event["kind"] == "explore-froze")
        .collect();
    match status {
        "title-failed" => lines.extend(title_line(events, true)),
        "engine-failed" => {
            let errors = engine_errors(events);
            let when = if events
                .iter()
                .any(|event| event["kind"] == "explore-map-sweep")
            {
                format!("on {}", place(last_map(events), None))
            } else {
                "while loading".into()
            };
            lines.push(match errors.as_slice() {
                [] => format!("The game crashed {when}; it recorded no error message."),
                [only] => format!("The game crashed {when}: {only}"),
                [first, .., last] => format!("The game crashed {when}: {first}, then {last}"),
            });
        }
        "froze" | "driver-timeout" if !freezes.is_empty() => {}
        "driver-timeout" => lines.push(format!(
            "The game stopped responding on {} and the run hit its time limit.",
            place(last_map(events), None)
        )),
        "boot-timeout" => {
            lines.push("The game did not reach its title screen in 90 seconds.".into())
        }
        "crashed" => {
            let errors = engine_errors(events);
            lines.push(match errors.last() {
                Some(last) => format!("The game process crashed: {last}"),
                None => "The game process crashed.".into(),
            });
        }
        "game-exited" => lines.push("The game closed itself during the run.".into()),
        "authored-map-blocked" => lines.push(
            "Game events took over every remaining map, so the sweep could not continue.".into(),
        ),
        "play-blocked" => lines.push(
            "Play could not go on, and this driver does not sweep the maps it never reached."
                .into(),
        ),
        "game-budget" => lines.push("The time budget ran out before every map was swept.".into()),
        "stopped" => lines.push("The run was stopped before it finished.".into()),
        "incomplete" => {
            lines.push("The screen monitor recorded nothing, so missed text is unknown.".into())
        }
        _ => {}
    }
    for (index, freeze) in freezes.iter().enumerate() {
        let context = &freeze["context"];
        let at = place(context["map"].as_u64(), context["event"].as_u64());
        let line = if context["restarted"] == true {
            format!("The game froze on {at}; skipped it and continued.")
        } else if index >= 3 {
            format!("The game froze on {at}; the restart limit was reached, so the run ended.")
        } else {
            format!(
                "The game froze on {at}; too little time was left to restart, so the run ended."
            )
        };
        lines.push(line);
    }
    if status != "title-failed" {
        lines.extend(title_line(events, false));
    }
    let mut loops = 0;
    for event in events.iter().filter(|event| {
        event["kind"] == "explore-error" && event["message"] == "Event loop never waits"
    }) {
        loops += 1;
        if loops <= 3 {
            let context = &event["context"];
            let page = context["page"]
                .as_u64()
                .map_or(String::new(), |page| format!(", page {page}"));
            lines.push(format!(
                "An event loop never waits on {}{page}; the explorer ended it.",
                place(context["map"].as_u64(), context["event"].as_u64())
            ));
        }
    }
    if loops > 3 {
        lines.push(format!("{} more event loops never wait.", loops - 3));
    }
    lines
}

/// How far the run got, from the explorer's progress records.
pub(crate) fn reached(events: &[Value]) -> Option<String> {
    let last = |stage: &str| {
        events
            .iter()
            .rev()
            .find(|event| event["kind"] == "explore-progress" && event["message"] == stage)
            .and_then(|event| {
                let context = &event["context"];
                Some((context["done"].as_u64()?, context["total"].as_u64()?))
            })
    };
    let playing = last("playing");
    let menus = last("menus");
    let maps = last("maps");
    if playing.is_none() && menus.is_none() && maps.is_none() {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    if let Some((done, total)) = playing {
        parts.push(format!("Maps reached in play {done} of {total}"));
    }
    if let Some((done, total)) = menus {
        parts.push(format!("Menus done {done} of {total}"));
    }
    parts.push(maps.map_or("Maps swept: none".to_owned(), |(done, total)| {
        format!("Maps swept {done} of {total}")
    }));
    Some(parts.join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn progress(stage: &str, done: u64, total: u64) -> Value {
        json!({"kind": "explore-progress", "message": stage, "context": {"done": done, "total": total}})
    }

    #[test]
    fn custom_title_is_named_whether_or_not_the_direct_start_worked() {
        let direct = json!({"kind": "explore-title", "message": "New game started directly",
            "context": {"scene": "Scene_UskTitle", "why": "no-command-window"}});
        assert_eq!(
            reasons("completed", std::slice::from_ref(&direct)),
            ["Stuck on the title screen (custom title Scene_UskTitle). Started a new game directly."]
        );
        let stuck = json!({"kind": "explore-error", "message": "First map did not start",
            "context": {"scene": "Scene_UskTitle", "direct": true}});
        assert_eq!(
            reasons("title-failed", &[direct, stuck.clone()]),
            ["Stuck on the title screen (custom title Scene_UskTitle). Started a new game directly, but the first map did not start."]
        );
        let mut command = stuck;
        command["context"] = json!({"scene": "Scene_Title", "direct": false, "command": true});
        assert_eq!(
            reasons("title-failed", &[command]),
            ["Stuck on the title screen (the standard title Scene_Title). The new game command ran, but the first map did not start."]
        );
    }

    #[test]
    fn engine_failure_names_the_first_and_last_error() {
        let events = [
            json!({"kind": "resource", "message": "Image failed to load", "path": "img/pictures/a.png"}),
            json!({"kind": "resource", "message": "Image failed to load", "path": "img/pictures/a.png"}),
            json!({"kind": "engine_error", "message": "Error\nDecryption error"}),
        ];
        assert_eq!(
            reasons("engine-failed", &events),
            ["The game crashed while loading: Image failed to load img/pictures/a.png, then Error — Decryption error"]
        );
    }

    #[test]
    fn freezes_say_where_and_whether_the_run_continued() {
        let events = [
            progress("menus", 10, 10),
            progress("maps", 2, 76),
            json!({"kind": "explore-froze", "context": {"map": 3, "event": 12, "restarted": true}}),
            json!({"kind": "explore-error", "message": "Event loop never waits",
                "context": {"map": 5, "event": 4, "page": 2}}),
            progress("maps", 70, 76),
            json!({"kind": "explore-froze", "context": {"map": 74, "event": null, "restarted": false}}),
        ];
        assert_eq!(
            reasons("froze", &events),
            [
                "The game froze on map 3 (event 12); skipped it and continued.",
                "The game froze on map 74; too little time was left to restart, so the run ended.",
                "An event loop never waits on map 5 (event 4), page 2; the explorer ended it.",
            ]
        );
        assert_eq!(
            reached(&events).as_deref(),
            Some("Menus done 10 of 10 · Maps swept 70 of 76")
        );
        assert_eq!(reached(&[]), None);
    }

    #[test]
    fn one_run_reports_both_phases_of_the_default_driver() {
        let events = [
            progress("playing", 3, 40),
            progress("menus", 6, 6),
            progress("maps", 12, 640),
        ];
        assert_eq!(
            reached(&events).as_deref(),
            Some("Maps reached in play 3 of 40 · Menus done 6 of 6 · Maps swept 12 of 640")
        );
        // Play alone keeps its phase, with no sweep behind it.
        assert_eq!(
            reached(std::slice::from_ref(&events[0])).as_deref(),
            Some("Maps reached in play 3 of 40 · Maps swept: none")
        );
    }

    #[test]
    fn a_full_run_has_no_reason() {
        assert!(reasons("completed", &[progress("maps", 3, 3)]).is_empty());
        assert_eq!(
            reasons(
                "driver-timeout",
                &[json!({"kind": "explore-map", "context": {"map": 9}})]
            ),
            ["The game stopped responding on map 9 and the run hit its time limit."]
        );
    }
}
