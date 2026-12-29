//! The light engine: TinyASR, by Telegram. It is built into the program (`app/tinyasr`), so only the model for
//! the spoken language is downloaded.

use std::error::Error;
use std::path::Path;

use tinyasr::{DEFAULT_BEAM, DEFAULT_CONTEXT_SCORE, Models, Transcription, Word};

use super::Hears;

pub struct Tiny {
    models: Models,
    language: String,
}

impl Tiny {
    /// `pauses` is the one that tells speech from silence
    pub fn load(model: &Path, pauses: &Path, language: &str) -> Result<Self, Box<dyn Error>> {
        let mut models = Models::load_file(model, pauses)?;
        // More threads make it barely faster and take CPU away from the game
        models.set_threads(2);
        // If it doesn't know the language, better to find out now
        Transcription::new(&models, language, DEFAULT_BEAM)?;
        Ok(Self { models, language: language.to_owned() })
    }
}

impl Hears for Tiny {
    fn hear(&self, samples: &[f32], words: &[String]) -> String {
        let Ok(mut heard) = Transcription::new(&self.models, &self.language, DEFAULT_BEAM) else { return String::new() };
        let words: Vec<String> = words.iter().map(|w| spoken(w)).collect();
        heard.set_context_phrases(&words.iter().map(String::as_str).collect::<Vec<_>>(), DEFAULT_CONTEXT_SCORE);
        heard.push(samples);
        heard.finish();
        text(heard.flatten())
    }
}

/// A word the way it is spoken: without the signs used in folder names
fn spoken(word: &str) -> String {
    word.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn text(words: impl Iterator<Item = Word>) -> String {
    let mut out = String::new();
    for word in words {
        if !out.is_empty() && !word.join {
            out.push(' ');
        }
        out += &word.text;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_words_as_they_are_written() {
        let words = |all: &[(&str, bool)]| text(all.iter().map(|(t, join)| Word { text: t.to_string(), start: 0.0, end: 0.0, join: *join }));
        assert_eq!(words(&[("Haz", false), ("un", false), ("commit.", false)]), "Haz un commit.");
        assert_eq!(words(&[("你", false), ("好", true), ("。", true)]), "你好。");
    }

    #[test]
    fn the_project_name_is_matched_as_spoken() {
        assert_eq!((spoken("mi_proyecto-2").as_str(), spoken("pull request").as_str(), spoken("#").as_str()), ("mi proyecto 2", "pull request", ""));
    }
}
