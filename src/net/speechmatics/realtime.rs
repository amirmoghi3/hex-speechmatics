//! The Speechmatics Realtime protocol: what one dictation's session sends and
//! what it makes of what the server says. No sockets, threads, or audio live
//! here; [`super::websocket`] moves the frames and
//! [`crate::windows::speechmatics::realtime`] owns a session's thread.

use serde_json::{Value, json};

use crate::dictation::PARAKEET_SAMPLE_RATE;
use crate::transcription::engine::Partial;

/// The endpoint that routes a session to the nearest region.
pub(crate) const ENDPOINT: &str = "wss://global.rt.speechmatics.com/v2/";

/// One `AddAudio` frame's worth of 16 kHz audio: 100 ms, small enough that a
/// stalled socket holds little, large enough that a session is not chatty.
pub(crate) const FRAME_SAMPLES: usize = PARAKEET_SAMPLE_RATE as usize / 10;

/// The seconds the server waits after a word ends before committing it. The
/// API allows 0.7 to 4; one second keeps live text moving without cutting
/// sentences short, and a release commits the rest at once
/// ([`force_end_of_utterance`]). Melia 1 and Oak 1 reject it, so they keep the
/// server's default and rely on that release.
const MAX_DELAY: f64 = 1.0;

/// What the settings ask one session to recognise.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Request<'a> {
    pub(crate) model: &'a str,
    /// The source language, or `multi` for Melia 1 and Oak 1.
    pub(crate) source: &'a str,
    /// The translation's language, or `off` to transcribe only.
    pub(crate) target: &'a str,
}

/// The `StartRecognition` that opens a session, validated exactly as the Batch
/// job's config is, so a combination the API would refuse is caught before a
/// connection is opened. Melia 1 and Oak 1 answer a session that names a
/// property they do not support with an error and a closed socket, so they get
/// only the three they take.
pub(crate) fn start_recognition(request: Request<'_>) -> Result<Value, String> {
    super::validated(request.model, request.source, request.target)?;
    let mut transcription = json!({
        "model": request.model,
        "language": request.source,
        "enable_partials": true,
    });
    if !super::multilingual(request.model) {
        transcription["max_delay"] = json!(MAX_DELAY);
    }
    let mut message = json!({
        "message": "StartRecognition",
        "audio_format": {
            "type": "raw",
            "encoding": "pcm_f32le",
            "sample_rate": PARAKEET_SAMPLE_RATE,
        },
        "transcription_config": transcription,
    });
    if request.target != "off" {
        message["translation_config"] =
            json!({"target_languages": [request.target], "enable_partials": true});
    }
    Ok(message)
}

/// Asks the server to commit the words it has heard, so a release does not
/// wait out [`MAX_DELAY`] for the last sentence.
pub(crate) fn force_end_of_utterance() -> Value {
    json!({"message": "ForceEndOfUtterance"})
}

/// Declares that no more audio follows; the server answers
/// [`Event::Ended`] once every word it heard is committed.
pub(crate) fn end_of_stream(last_seq_no: u64) -> Value {
    json!({"message": "EndOfStream", "last_seq_no": last_seq_no})
}

/// One server message, reduced to what a session acts on. Every other message
/// — `AudioAdded`, `Info`, `LanguageInfo`, `EndOfUtterance`, and anything a
/// later API version adds — is [`Event::Ignored`], so an addition cannot break
/// a dictation.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// `RecognitionStarted`: audio may be sent from here on.
    Started {
        /// The character the language pack puts between words, which joins the
        /// committed utterances (`""` for Japanese, `" "` for English).
        delimiter: String,
    },
    /// `AddPartialTranscript` (committed: false) or `AddTranscript` (true).
    Transcript { text: String, committed: bool },
    /// `AddPartialTranslation` (committed: false) or `AddTranslation` (true).
    Translation { text: String, committed: bool },
    /// `EndOfTranscript`: the session said everything it heard.
    Ended,
    /// `Warning`: the session carries on, and this is worth a log line.
    Warning(String),
    /// `Error`: the session is over and will say no more.
    Failure(String),
    /// A message a session does not act on.
    Ignored,
}

/// What one server message means. A message that is not JSON, or that carries
/// no text a dictation can use, is ignored rather than an error.
pub(crate) fn parse(message: &str) -> Event {
    let Ok(value) = serde_json::from_str::<Value>(message) else {
        return Event::Ignored;
    };
    match value["message"].as_str() {
        Some("RecognitionStarted") => Event::Started {
            delimiter: value["language_pack_info"]["word_delimiter"]
                .as_str()
                .unwrap_or(" ")
                .to_owned(),
        },
        Some("EndOfTranscript") => Event::Ended,
        Some("AddTranscript") | Some("AddPartialTranscript") => {
            transcript_text(&value).map_or(Event::Ignored, |text| Event::Transcript {
                text,
                committed: value["message"] == "AddTranscript",
            })
        }
        Some("AddTranslation") | Some("AddPartialTranslation") => {
            translation_text(&value).map_or(Event::Ignored, |text| Event::Translation {
                text,
                committed: value["message"] == "AddTranslation",
            })
        }
        Some("Warning") => Event::Warning(reason(&value, "a warning")),
        Some("Error") => Event::Failure(reason(&value, "an unnamed error")),
        _ => Event::Ignored,
    }
}

/// A transcript's own text, which the server formats and punctuates.
fn transcript_text(value: &Value) -> Option<String> {
    let text = value["metadata"]["transcript"].as_str()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// A translation's sentences, joined as the Batch transcript joins its parts.
fn translation_text(value: &Value) -> Option<String> {
    let parts = value["results"]
        .as_array()?
        .iter()
        .filter_map(|sentence| sentence["content"].as_str().map(str::trim))
        .filter(|sentence| !sentence.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!parts.is_empty()).then_some(parts)
}

/// A `Warning`'s or `Error`'s own words, for a log line and a failure message.
fn reason(value: &Value, fallback: &str) -> String {
    value["reason"]
        .as_str()
        .or_else(|| value["type"].as_str())
        .unwrap_or(fallback)
        .to_owned()
}

/// What a finished session heard.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    /// Utterances the server committed: text that will not change.
    Committed(String),
    /// A hypothesis the server never committed.
    Provisional(String),
    /// No speech at all.
    Nothing,
}

/// One session's text: the utterances it committed, and its hypothesis for the
/// utterance being spoken. A session that asked for a translation keeps the
/// translation and ignores the transcript, because the translation is what a
/// dictation delivers.
#[derive(Debug, Default)]
pub(crate) struct Transcript {
    translated: bool,
    /// The character between words, as the language pack reported it.
    delimiter: String,
    committed: Vec<String>,
    partial: Option<String>,
}

impl Transcript {
    /// An empty transcript for a session; `translated` when it asked for one.
    pub(crate) fn new(translated: bool) -> Self {
        Self {
            translated,
            delimiter: " ".to_owned(),
            committed: Vec::new(),
            partial: None,
        }
    }

    /// Folds one event in and reports whether the text a listener would show
    /// changed, so a capture loop publishes only what is new.
    pub(crate) fn observe(&mut self, event: &Event) -> bool {
        if let Event::Started { delimiter } = event {
            // The language pack's own separator: a space for English, nothing
            // for Japanese. `parse` already defaults a missing one to a space.
            self.delimiter = delimiter.clone();
            return false;
        }
        let Some((text, committed)) = self.carries(event) else {
            return false;
        };
        let before = self.partial();
        if committed {
            self.partial = None;
            self.committed.push(text);
        } else {
            self.partial = Some(text);
        }
        self.partial() != before
    }

    /// The text an event carries, when this session delivers that kind: a
    /// session that asked for a translation keeps the translation and ignores
    /// the transcript, because the translation is what its dictation delivers.
    fn carries(&self, event: &Event) -> Option<(String, bool)> {
        match event {
            Event::Transcript { text, committed } if !self.translated => {
                Some((text.clone(), *committed))
            }
            Event::Translation { text, committed } if self.translated => {
                Some((text.clone(), *committed))
            }
            _ => None,
        }
    }

    /// The text to show: the committed utterances as `stable`, and the
    /// hypothesis being spoken as `tentative`.
    pub(crate) fn partial(&self) -> Partial {
        Partial {
            stable: self.join(&self.committed),
            tentative: self.partial.clone().unwrap_or_default(),
        }
    }

    /// The text a finished session heard, and how much of it the server
    /// committed. A failure with nothing committed leaves the whole clip to
    /// the Batch API, so a dictation is never transcribed twice; a hypothesis
    /// the server never committed still stands when the session ended cleanly,
    /// which is what a very short capture ends on.
    pub(crate) fn heard(&self) -> Heard {
        if let Some(text) = self.committed_text() {
            return Heard::Committed(text);
        }
        match self.partial.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Heard::Provisional(text.to_owned()),
            _ => Heard::Nothing,
        }
    }

    /// The committed utterances, or `None` when the server committed none.
    fn committed_text(&self) -> Option<String> {
        if self.committed.is_empty() {
            return None;
        }
        let text = self.join(&self.committed);
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    }

    fn join(&self, parts: &[String]) -> String {
        parts.join(&self.delimiter)
    }
}

#[cfg(test)]
mod tests;
