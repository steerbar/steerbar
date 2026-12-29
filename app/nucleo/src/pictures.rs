//! Screenshots Steerbar no longer has. It only keeps them in memory, so that no pictures of your screen are
//! left on disk, and they are lost when it closes. Claude Code leaves them in the conversation: if one is
//! missing, it is read from there.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::sync::Mutex;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use bytes::Bytes;
use serde_json::Value;

use crate::hub::Hub;
use crate::score::MAX_LINE;

/// The card asks for several at once, and a single read brings them all
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub fn is_picture(mime: &str) -> bool {
    matches!(mime, "image/png" | "image/jpeg" | "image/gif" | "image/webp")
}

/// Restores the ones missing from the session this screenshot belongs to
pub fn recover(hub: &Hub, id: &str) {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    if hub.image(id).is_some() {
        return;
    }
    let Some((session, transcript, lost)) = hub.lost_images(id) else { return };
    let mut found = find(Path::new(&transcript), &lost);
    for id in &lost {
        if let Some((mime, bytes)) = found.remove(id) {
            hub.add_image(&session, id, &mime, bytes);
        }
    }
}

type Found = HashMap<String, (String, Bytes)>;

/// Each subagent writes to its own file, right beside it
fn find(transcript: &Path, lost: &[String]) -> Found {
    let mut found = Found::new();
    let team = fs::read_dir(transcript.with_extension("").join("subagents")).into_iter().flatten().flatten().map(|entry| entry.path());
    for path in std::iter::once(transcript.to_owned()).chain(team.filter(|path| path.extension().is_some_and(|e| e == "jsonl"))) {
        if found.len() == lost.len() {
            break;
        }
        let _ = look(&path, lost, &mut found);
    }
    found
}

fn look(path: &Path, lost: &[String], found: &mut Found) -> io::Result<()> {
    // The plugin names them after the tool that made them and their position among what it returned
    let calls: Vec<&str> = lost.iter().filter_map(|id| Some(id.rsplit_once('-')?.0)).collect();
    let (mut file, mut line) = (BufReader::new(File::open(path)?), Vec::new());
    while found.len() < lost.len() && Read::take(&mut file, MAX_LINE).read_until(b'\n', &mut line)? > 0 {
        // Parsing the whole line costs far more than checking whether it mentions one
        if let Ok(text) = str::from_utf8(&line)
            && text.contains("\"image\"")
            && calls.iter().any(|call| text.contains(call))
            && let Ok(row) = serde_json::from_str::<Value>(text)
        {
            for block in row["message"]["content"].as_array().into_iter().flatten().filter(|block| block["type"] == "tool_result") {
                let call = block["tool_use_id"].as_str().unwrap_or_default();
                let pictures = block["content"].as_array().into_iter().flatten().filter(|part| part["type"] == "image" && part["source"]["type"] == "base64");
                for (n, part) in pictures.enumerate() {
                    let (id, mime) = (format!("{call}-{n}"), part["source"]["media_type"].as_str().unwrap_or_default());
                    if lost.contains(&id)
                        && is_picture(mime)
                        && let Ok(bytes) = BASE64_STANDARD.decode(part["source"]["data"].as_str().unwrap_or_default())
                    {
                        found.insert(id, (mime.to_owned(), bytes.into()));
                    }
                }
            }
        }
        line.clear();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, json};

    use super::*;

    fn set(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    fn row(call: &str, pictures: &[&str]) -> String {
        let text = json!({ "type": "text", "text": "aquí está" });
        let parts: Vec<Value> = std::iter::once(text).chain(pictures.iter().map(|what| json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": BASE64_STANDARD.encode(what) } }))).collect();
        json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": call, "content": parts }] } }).to_string() + "\n"
    }

    #[test]
    fn after_reopening_screenshots_come_from_the_conversation() {
        let dir = std::env::temp_dir().join(format!("steerbar-capturas-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("mia/subagents")).unwrap();
        let spoken = json!({ "type": "user", "message": { "role": "user", "content": "una \"image\" de c1" } }).to_string() + "\n";
        fs::write(dir.join("mia.jsonl"), spoken + "esto no es una línea entera c1 \"image\"\n" + &row("c1", &["uno", "dos"]) + &row("c9", &["no la pide nadie"])).unwrap();
        fs::write(dir.join("mia/subagents/agent-x.jsonl"), row("c2", &["la del subagente"])).unwrap();
        fs::write(dir.join("otra.jsonl"), row("c3", &["de otra"])).unwrap();

        // Just opened: the plugin says which ones there were, but nobody has them
        let hub = Hub::default();
        let list = |ids: &[&str]| ids.iter().map(|id| json!({ "id": id, "tool": "x", "at": 1 })).collect::<Vec<_>>();
        let tell = |session: &str, ids: &[&str]| hub.plug(session, set(json!({ "app": "claude", "transcript": dir.join(format!("{session}.jsonl")).to_str().unwrap(), "images": list(ids) })), None);
        tell("mia", &["c1-0", "c1-1", "c2-0", "c3-0", "c4-0"]);
        tell("otra", &["c3-0"]);
        let see = |id: &str| hub.image(id).map(|image| (image.mime.clone(), String::from_utf8(image.bytes.to_vec()).unwrap()));
        assert_eq!(see("c1-1"), None);

        recover(&hub, "c1-1");
        assert_eq!(see("c1-1"), Some(("image/png".into(), "dos".into())));
        assert_eq!((see("c1-0").unwrap().1, see("c2-0").unwrap().1), ("uno".into(), "la del subagente".into()), "one read brings them all");
        assert!(see("c9-0").is_none() && see("c4-0").is_none(), "neither the ones not announced nor the ones not there");

        // Claiming one as its own doesn't let it get one from another conversation
        assert_eq!(see("c3-0"), None);
        fs::remove_dir_all(dir).unwrap();
    }
}
