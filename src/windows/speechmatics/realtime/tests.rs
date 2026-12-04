use std::collections::VecDeque;

use super::*;

/// One moment in a dictation, as the session's thread sees it: the server says
/// something, nothing arrives, the capture speaks, or it ends.
enum Step {
    /// The server sends this message.
    Says(String),
    /// Nothing arrives on the socket.
    Quiet,
    /// The capture feeds this much audio.
    Speak(Vec<f32>),
    /// The shortcut is released, with the clip's remaining audio.
    Release(Vec<f32>),
    /// The dictation is cancelled.
    Cancel,
}

fn says(message: &str) -> Step {
    Step::Says(message.to_owned())
}

/// A socket that plays the server and the capture together, so a test scripts
/// one timeline instead of racing two.
struct Fake {
    sent: Vec<Sent>,
    steps: VecDeque<Step>,
    commands: mpsc::Sender<Command>,
    closes: usize,
}

/// What the session sent, in order: a text message, or audio and its length in
/// samples.
#[derive(Debug, PartialEq)]
enum Sent {
    Text(String),
    Audio(usize),
}

impl Fake {
    /// The text messages the session sent, in order.
    fn texts(&self) -> Vec<&str> {
        self.sent
            .iter()
            .filter_map(|sent| match sent {
                Sent::Text(text) => Some(text.as_str()),
                Sent::Audio(_) => None,
            })
            .collect()
    }

    /// The audio frames the session sent, as sample counts.
    fn frames(&self) -> Vec<usize> {
        self.sent
            .iter()
            .filter_map(|sent| match sent {
                Sent::Audio(samples) => Some(*samples),
                Sent::Text(_) => None,
            })
            .collect()
    }
}

impl Socket for Fake {
    /// One step per poll, as a real socket has one moment per read: a step that
    /// only queues a command gives the session's loop its next turn before
    /// anything else arrives.
    fn poll(&mut self) -> Result<Option<String>, String> {
        match self.steps.pop_front() {
            Some(Step::Says(text)) => Ok(Some(text)),
            Some(Step::Quiet) => Ok(None),
            Some(Step::Speak(samples)) => {
                let _ = self.commands.send(Command::Audio(samples));
                Ok(None)
            }
            Some(Step::Release(samples)) => {
                if !samples.is_empty() {
                    let _ = self.commands.send(Command::Audio(samples));
                }
                let _ = self.commands.send(Command::Finish);
                Ok(None)
            }
            Some(Step::Cancel) => {
                let _ = self.commands.send(Command::Cancel);
                Ok(None)
            }
            None => Ok(None),
        }
    }

    fn send_text(&mut self, text: &str) -> Result<(), String> {
        self.sent.push(Sent::Text(text.to_owned()));
        Ok(())
    }

    fn send_binary(&mut self, audio: &[u8]) -> Result<(), String> {
        self.sent.push(Sent::Audio(audio.len() / size_of::<f32>()));
        Ok(())
    }

    fn close(&mut self) {
        self.closes += 1;
    }
}

const STARTED: &str = r#"{"message":"RecognitionStarted"}"#;
const ENDED: &str = r#"{"message":"EndOfTranscript"}"#;

fn said(message: &str, text: &str) -> String {
    format!(r#"{{"message":"{message}","metadata":{{"transcript":{text:?}}}}}"#)
}

fn translated(message: &str, text: &str) -> String {
    format!(r#"{{"message":"{message}","results":[{{"content":{text:?}}}]}}"#)
}

/// Timeouts short enough that a test never sits through a real wait.
fn fast() -> Timeouts {
    Timeouts {
        start: Duration::from_millis(200),
        finish: Duration::from_millis(100),
        poll: Duration::from_millis(1),
    }
}

fn recognition() -> Recognition {
    Recognition {
        model: "enhanced".into(),
        source: "en".into(),
        target: "off".into(),
    }
}

/// Runs one timeline and reports what the session made of it.
fn run(steps: Vec<Step>, recognition: Recognition) -> (Result<Heard, String>, Fake, State) {
    let (sender, inbox) = mpsc::channel();
    let state: State = Arc::new(Mutex::new(Shared::default()));
    let mut fake = Fake {
        sent: Vec::new(),
        steps: steps.into(),
        commands: sender,
        closes: 0,
    };
    let heard = converse(&mut fake, &state, &inbox, &recognition, fast());
    (heard, fake, state)
}

/// The text the session published for the HUD, if any.
fn published(state: &State) -> Option<Partial> {
    let mut seen = 0;
    state
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .partials
        .newer_than(&mut seen)
}

#[test]
fn audio_goes_out_in_frames_and_a_release_flushes_the_rest() {
    // A frame and a tenth: the whole frame goes at once, and the remainder
    // waits for the release.
    let (heard, fake, _) = run(
        vec![
            Step::Speak(vec![0.5; realtime::FRAME_SAMPLES]),
            says(STARTED),
            Step::Speak(vec![0.5; 160]),
            Step::Quiet,
            Step::Release(Vec::new()),
            Step::Quiet,
            says(&said("AddTranscript", "Hello world.")),
            says(ENDED),
        ],
        recognition(),
    );
    assert_eq!(heard, Ok(Heard::Committed("Hello world.".to_owned())));
    assert_eq!(
        fake.frames(),
        vec![realtime::FRAME_SAMPLES, 160],
        "the remainder went out only once the capture ended"
    );
    let texts = fake.texts();
    assert!(texts[0].contains("StartRecognition"), "{}", texts[0]);
    assert!(texts[0].contains("pcm_f32le"), "{}", texts[0]);
    assert_eq!(texts[1], r#"{"message":"ForceEndOfUtterance"}"#);
    let end: serde_json::Value = serde_json::from_str(texts[2]).expect("JSON");
    assert_eq!(end["message"], "EndOfStream");
    assert_eq!(end["last_seq_no"], 2);
}

#[test]
fn a_session_sends_no_audio_before_the_server_is_ready() {
    let (heard, fake, _) = run(
        vec![
            Step::Speak(vec![0.25; 320]),
            Step::Quiet,
            says(STARTED),
            Step::Quiet,
            Step::Release(Vec::new()),
            says(ENDED),
        ],
        recognition(),
    );
    assert_eq!(heard, Ok(Heard::Nothing));
    // The audio captured while the connection opened was held, then sent whole.
    assert_eq!(fake.frames(), vec![320]);
}

#[test]
fn partials_reach_the_plate_as_they_change() {
    let (heard, _, state) = run(
        vec![
            says(STARTED),
            says(&said("AddPartialTranscript", "Hel")),
            says(&said("AddPartialTranscript", "Hello")),
            says(&said("AddTranscript", "Hello world.")),
            Step::Release(Vec::new()),
            says(ENDED),
        ],
        recognition(),
    );
    assert_eq!(heard, Ok(Heard::Committed("Hello world.".to_owned())));
    // The last thing the HUD was told: the committed sentence, with no
    // hypothesis left after it.
    assert_eq!(
        published(&state),
        Some(Partial {
            stable: "Hello world.".to_owned(),
            tentative: String::new()
        })
    );
}

#[test]
fn a_translation_session_delivers_the_translation() {
    let (heard, fake, state) = run(
        vec![
            says(STARTED),
            says(&said("AddPartialTranscript", "Hello wor")),
            says(&translated("AddPartialTranslation", "Hola mun")),
            says(&translated("AddTranslation", "Hola mundo.")),
            Step::Release(Vec::new()),
            says(ENDED),
        ],
        Recognition {
            model: "standard".into(),
            source: "en".into(),
            target: "es".into(),
        },
    );
    assert_eq!(heard, Ok(Heard::Committed("Hola mundo.".to_owned())));
    assert!(fake.texts()[0].contains("translation_config"));
    // The transcript's own words never reach the plate: the translation is what
    // the dictation pastes.
    assert_eq!(
        published(&state),
        Some(Partial {
            stable: "Hola mundo.".to_owned(),
            tentative: String::new()
        })
    );
}

#[test]
fn a_server_error_leaves_the_dictation_to_the_batch_api() {
    let (heard, _, state) = run(
        vec![
            says(STARTED),
            Step::Speak(vec![0.5; 160]),
            says(r#"{"message":"Error","type":"quota_exceeded"}"#),
        ],
        recognition(),
    );
    assert_eq!(heard, Err("quota_exceeded".to_owned()));
    let mut shared = state.lock().unwrap_or_else(|error| error.into_inner());
    shared.failure = Some("quota_exceeded".to_owned());
    shared.done = true;
    // Nothing was committed, so the clip is sent to the Batch API instead.
    assert_eq!(outcome(&shared), Err("quota_exceeded".to_owned()));
}

#[test]
fn committed_words_stand_even_when_the_session_then_failed() {
    let shared = Shared {
        text: Some("Hello.".to_owned()),
        failure: Some("the connection dropped".to_owned()),
        done: true,
        ..Shared::default()
    };
    assert_eq!(outcome(&shared), Ok(Some("Hello.".to_owned())));
}

#[test]
fn a_clean_end_on_an_uncommitted_hypothesis_keeps_it() {
    let shared = Shared {
        provisional: Some("yes".to_owned()),
        done: true,
        ..Shared::default()
    };
    assert_eq!(outcome(&shared), Ok(Some("yes".to_owned())));
}

#[test]
fn silence_is_an_answer_not_a_failure() {
    let shared = Shared {
        done: true,
        ..Shared::default()
    };
    assert_eq!(outcome(&shared), Ok(None));
}

#[test]
fn a_release_before_the_server_is_ready_leaves_the_clip_to_the_batch_api() {
    let (heard, fake, _) = run(
        vec![Step::Speak(vec![0.5; 160]), Step::Release(Vec::new())],
        recognition(),
    );
    assert_eq!(
        heard,
        Err("Speechmatics did not start before the dictation ended.".to_owned())
    );
    assert!(fake.frames().is_empty(), "no audio went out");
}

#[test]
fn a_session_that_never_starts_gives_up() {
    let (heard, fake, _) = run(vec![Step::Speak(vec![0.5; 160])], recognition());
    assert_eq!(heard, Err("Speechmatics did not start in time.".to_owned()));
    assert!(fake.frames().is_empty());
}

#[test]
fn a_server_that_never_finishes_costs_only_the_tail() {
    let (heard, _, _) = run(
        vec![
            says(STARTED),
            says(&said("AddTranscript", "Hello.")),
            Step::Release(Vec::new()),
        ],
        recognition(),
    );
    // `EndOfTranscript` never came, so what was committed is delivered.
    assert_eq!(heard, Ok(Heard::Committed("Hello.".to_owned())));
}

#[test]
fn a_cancel_stops_the_session_without_any_more_audio() {
    let (heard, fake, _) = run(
        vec![
            says(STARTED),
            Step::Speak(vec![0.5; 160]),
            Step::Cancel,
            says(&said("AddTranscript", "Hello.")),
        ],
        recognition(),
    );
    assert_eq!(heard, Err("The dictation was cancelled.".to_owned()));
    assert_eq!(fake.texts().len(), 1, "only StartRecognition was sent");
}

#[test]
fn a_warning_is_logged_and_the_session_carries_on() {
    let (heard, _, _) = run(
        vec![
            says(STARTED),
            says(r#"{"message":"Warning","type":"duration_limit_exceeded","reason":"too long"}"#),
            says(&said("AddTranscript", "Hello.")),
            Step::Release(Vec::new()),
            says(ENDED),
        ],
        recognition(),
    );
    assert_eq!(heard, Ok(Heard::Committed("Hello.".to_owned())));
}

#[test]
fn audio_frames_carry_little_endian_floats() {
    assert_eq!(
        audio_frame(&[1.0, -1.0]),
        vec![0, 0, 128, 63, 0, 0, 128, 191]
    );
    assert!(audio_frame(&[]).is_empty());
}
