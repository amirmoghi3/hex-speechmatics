//! One dictation's Speechmatics Realtime session: a thread that streams the
//! capture's audio as it is spoken and keeps the text the server hears.
//!
//! The capture loop never waits on this thread. Audio goes in through a bounded
//! queue, new text comes out through [`crate::transcription::engine::Partials`]
//! for the HUD's live-text plate, and only the output worker waits for the
//! final words. A session that never said anything reports why, so the
//! dictation can be sent to the Batch API instead.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use crate::net::speechmatics::realtime::{self, Event, Heard, Request, Transcript};
use crate::net::speechmatics::websocket::{Connection, Socket};
use crate::transcription::engine::{Partial, Partials};

/// The audio the queue holds before a feed is refused: about a minute at
/// 16 kHz, in the chunks a capture delivers. A session that falls this far
/// behind is not recovering, and the whole clip goes to the Batch API instead.
const QUEUE_CHUNKS: usize = 6_000;
/// How long opening the connection and starting the recognition may take.
const START_TIMEOUT: Duration = Duration::from_secs(8);
/// How long a release waits for the server's last words after `EndOfStream`.
const FINISH_TIMEOUT: Duration = Duration::from_secs(3);
/// How long the output worker waits for a finished session: a little longer
/// than the session's own deadline, so the session's answer is the one a
/// dictation reports.
pub(crate) const WAIT: Duration = Duration::from_secs(FINISH_TIMEOUT.as_secs() + 1);
/// The session thread's poll interval: the longest audio waits to be sent.
const POLL: Duration = Duration::from_millis(10);

/// What a session's thread and its owner share.
#[derive(Default)]
struct Shared {
    /// The text the session has heard; only its thread writes it.
    partials: Partials,
    /// Why the session said nothing, when it said nothing.
    failure: Option<String>,
    /// The utterances the server committed.
    text: Option<String>,
    /// A hypothesis the server never committed, which only stands when the
    /// session ended cleanly.
    provisional: Option<String>,
    /// The thread is done, so every field above is final.
    done: bool,
}

type State = Arc<Mutex<Shared>>;

/// What the session's owner asks of its thread.
enum Command {
    /// Audio to send, in capture order.
    Audio(Vec<f32>),
    /// The capture ended: send what is left, ask for the final words, and stop.
    Finish,
    /// The capture was cancelled: stop without waiting for anything.
    Cancel,
}

/// One dictation's live session. Feed it the capture's audio, read its text
/// with [`Session::take_partial`], then [`Session::end`] it at the release and
/// [`Session::wait`] for the words on the output worker. Dropping it cancels.
pub(crate) struct Session {
    commands: SyncSender<Command>,
    state: State,
    partials: Partials,
    /// The partial version [`Session::take_partial`] last returned.
    seen: u64,
    ended: AtomicBool,
}

impl Session {
    /// Opens a session for `recognition`. Only a missing key or a thread that
    /// could not start is reported here: a connection that fails shows up when
    /// the text is asked for, so a capture never waits on a socket to begin.
    pub(crate) fn start(recognition: Recognition) -> Result<Self, String> {
        let key = super::read_key()?.ok_or("Add your Speechmatics API key in Settings › Labs.")?;
        let (commands, inbox) = mpsc::sync_channel(QUEUE_CHUNKS);
        let state: State = Arc::new(Mutex::new(Shared::default()));
        let partials = state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .partials
            .clone();
        let thread_state = state.clone();
        thread::Builder::new()
            .name("speechmatics-realtime".to_owned())
            .spawn(move || run(thread_state, inbox, key, recognition))
            .map_err(|_| "Could not start the Speechmatics session.".to_owned())?;
        Ok(Self {
            commands,
            state,
            partials,
            seen: 0,
            ended: AtomicBool::new(false),
        })
    }

    /// Hands the session audio from the capture. Never waits: a full queue or a
    /// session that stopped refuses it, and the caller knows the clip needs the
    /// Batch API.
    pub(crate) fn feed(&mut self, samples: &[f32]) -> bool {
        if samples.is_empty() {
            return !self.ended.load(Ordering::Acquire);
        }
        match self.commands.try_send(Command::Audio(samples.to_vec())) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                self.fail("Speechmatics could not keep up with the audio.");
                false
            }
            Err(TrySendError::Disconnected(_)) => {
                self.fail("The Speechmatics session stopped.");
                false
            }
        }
    }

    /// The text the session has heard since the last call, for the HUD's plate
    /// and Labs › Stop phrase. Provisional: the finished session's text
    /// replaces it.
    pub(crate) fn take_partial(&mut self) -> Option<Partial> {
        self.partials.newer_than(&mut self.seen)
    }

    /// Tells the session the capture ended and hands it the clip's remaining
    /// audio. The thread asks the server for the final words and stops; this
    /// never waits for them.
    pub(crate) fn end(&mut self, remainder: &[f32]) {
        if self.ended.swap(true, Ordering::AcqRel) {
            return;
        }
        if !remainder.is_empty()
            && self
                .commands
                .try_send(Command::Audio(remainder.to_vec()))
                .is_err()
        {
            self.fail("Speechmatics could not keep up with the audio.");
        }
        if self.commands.try_send(Command::Finish).is_err() {
            self.fail("The Speechmatics session stopped.");
        }
    }

    /// Waits for the session's words: `Ok(Some(text))` when it heard speech,
    /// `Ok(None)` when it heard none, and `Err` when it failed without the
    /// server committing anything, which is when the Batch API should answer
    /// instead.
    pub(crate) fn wait(&self, timeout: Duration) -> Result<Option<String>, String> {
        let deadline = Instant::now() + timeout;
        loop {
            {
                let shared = self.state.lock().unwrap_or_else(|error| error.into_inner());
                if shared.done {
                    return outcome(&shared);
                }
            }
            if Instant::now() >= deadline {
                return Err("Speechmatics did not finish in time.".into());
            }
            thread::sleep(POLL / 2);
        }
    }

    /// Records a failure the owner saw, without ending the thread: text the
    /// session already committed still wins over it.
    fn fail(&self, reason: &str) {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .failure
            .get_or_insert_with(|| reason.to_owned());
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // A cancelled capture stops the thread at once; a finished one is
        // already on its way out.
        if !self.ended.load(Ordering::Acquire) {
            let _ = self.commands.try_send(Command::Cancel);
        }
    }
}

/// The recognition one session asks for, as owned strings its thread keeps.
#[derive(Clone, Debug)]
pub(crate) struct Recognition {
    pub(crate) model: String,
    /// The source language, or `multi` for Melia 1 and Oak 1.
    pub(crate) source: String,
    /// The translation's language, or `off` to transcribe only.
    pub(crate) target: String,
}

impl Recognition {
    /// Whether this session asked for a translation, which replaces the
    /// transcript as the text a dictation delivers.
    pub(crate) fn translated(&self) -> bool {
        self.target != "off"
    }

    fn request(&self) -> Request<'_> {
        Request {
            model: &self.model,
            source: &self.source,
            target: &self.target,
        }
    }
}

/// The session's thread: it reports what the server committed, or why there is
/// nothing. It logs word counts and reasons, never the words.
fn run(state: State, inbox: Receiver<Command>, key: Zeroizing<String>, recognition: Recognition) {
    let started = Instant::now();
    let outcome = stream(&state, &inbox, key.as_str(), &recognition);
    let ms = started.elapsed().as_millis() as u64;
    let mut shared = state.lock().unwrap_or_else(|error| error.into_inner());
    match outcome {
        Ok(Heard::Committed(text)) => {
            tracing::info!(
                ms,
                words = text.split_whitespace().count(),
                "a Speechmatics session committed its dictation"
            );
            shared.text = Some(text);
        }
        Ok(Heard::Provisional(text)) => {
            tracing::info!(
                ms,
                words = text.split_whitespace().count(),
                "a Speechmatics session ended before the server committed its words"
            );
            shared.provisional = Some(text);
        }
        Ok(Heard::Nothing) => {
            tracing::info!(ms, "a Speechmatics session heard no speech");
        }
        Err(failure) => {
            tracing::info!(failure, ms, "a Speechmatics session did not finish");
            shared.failure.get_or_insert(failure);
        }
    }
    shared.done = true;
}

/// How long a session waits at each of its stages. These are a dictation's;
/// a test shortens them so it does not sit through a real timeout.
#[derive(Clone, Copy)]
struct Timeouts {
    /// Opening the socket and hearing `RecognitionStarted`.
    start: Duration,
    /// The server's last words after `EndOfStream`.
    finish: Duration,
    /// How long the thread idles between one poll and the next.
    poll: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            start: START_TIMEOUT,
            finish: FINISH_TIMEOUT,
            poll: POLL,
        }
    }
}

/// Opens the session, then closes it whatever happened: the server stops
/// counting a session the moment its socket goes.
fn stream(
    state: &State,
    inbox: &Receiver<Command>,
    key: &str,
    recognition: &Recognition,
) -> Result<Heard, String> {
    let mut socket = Connection::connect(realtime::ENDPOINT, key)?;
    let outcome = converse(&mut socket, state, inbox, recognition, Timeouts::default());
    socket.close();
    outcome
}

/// Streams the audio the capture sends and returns the text the server
/// committed.
fn converse<S: Socket>(
    socket: &mut S,
    state: &State,
    inbox: &Receiver<Command>,
    recognition: &Recognition,
    timeouts: Timeouts,
) -> Result<Heard, String> {
    let start = realtime::start_recognition(recognition.request())?;
    socket.send_text(&start.to_string())?;
    let partials = state
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .partials
        .clone();
    let mut transcript = Transcript::new(recognition.translated());
    // Audio captured before the server is ready waits here, so a slow
    // connection costs latency, never words.
    let mut held: Vec<f32> = Vec::new();
    let mut pending: Vec<f32> = Vec::new();
    let mut sent: u64 = 0;
    let mut started = false;
    let mut ending = false;
    let start_deadline = Instant::now() + timeouts.start;
    // When the wait for the server's last words ends, once it began.
    let mut awaited: Option<Instant> = None;
    loop {
        match inbox.try_recv() {
            Ok(Command::Audio(samples)) => {
                if started {
                    pending.extend(samples);
                } else {
                    held.extend(samples);
                }
            }
            Ok(Command::Finish) => {
                if !started {
                    return Err("Speechmatics did not start before the dictation ended.".into());
                }
                ending = true;
            }
            Ok(Command::Cancel) => return Err("The dictation was cancelled.".into()),
            Err(TryRecvError::Empty) => {}
            // The capture is gone: finish as a release would, so anything
            // already heard is not thrown away.
            Err(TryRecvError::Disconnected) => {
                if !started {
                    return Err("Speechmatics did not start before the dictation ended.".into());
                }
                ending = true;
            }
        }
        if !started && Instant::now() >= start_deadline {
            return Err("Speechmatics did not start in time.".into());
        }
        if started {
            send_frames(socket, &mut pending, &mut sent, ending)?;
        }
        match read(socket, &mut transcript, &partials)? {
            Some(Event::Started { .. }) => {
                started = true;
                pending.append(&mut held);
            }
            Some(Event::Ended) => return Ok(transcript.heard()),
            Some(Event::Failure(reason)) => return Err(reason),
            _ => {}
        }
        if ending {
            // Everything left goes out, however short, then the server is asked
            // to commit what it heard.
            send_frames(socket, &mut pending, &mut sent, true)?;
            socket.send_text(&realtime::force_end_of_utterance().to_string())?;
            socket.send_text(&realtime::end_of_stream(sent).to_string())?;
            ending = false;
            awaited = Some(Instant::now() + timeouts.finish);
        }
        // A server that does not answer in time costs the tail of a dictation,
        // not all of it: what it committed stands.
        if awaited.is_some_and(|deadline| Instant::now() >= deadline) {
            return Ok(transcript.heard());
        }
        thread::sleep(timeouts.poll);
    }
}

/// Reads every message waiting on the socket, publishing text as it changes.
/// Returns the event that starts or ends a phase, if one arrived; anything else
/// already waiting stays on the socket for the next call.
fn read<S: Socket>(
    socket: &mut S,
    transcript: &mut Transcript,
    partials: &Partials,
) -> Result<Option<Event>, String> {
    loop {
        let Some(message) = socket.poll()? else {
            return Ok(None);
        };
        let event = realtime::parse(&message);
        if transcript.observe(&event) {
            partials.publish(transcript.partial());
        }
        match event {
            Event::Warning(reason) => tracing::warn!(reason, "Speechmatics reported a warning"),
            Event::Started { .. } | Event::Ended | Event::Failure(_) => return Ok(Some(event)),
            _ => {}
        }
    }
}

/// Sends whole frames of `pending`, and — when `flush` — whatever is left of
/// it, so a release's last words are not held back for a full frame.
fn send_frames<S: Socket>(
    socket: &mut S,
    pending: &mut Vec<f32>,
    sent: &mut u64,
    flush: bool,
) -> Result<(), String> {
    while pending.len() >= realtime::FRAME_SAMPLES || (flush && !pending.is_empty()) {
        let frame = pending.len().min(realtime::FRAME_SAMPLES);
        let audio = audio_frame(&pending[..frame]);
        pending.drain(..frame);
        socket.send_binary(&audio)?;
        *sent += 1;
    }
    Ok(())
}

/// What a finished session means for its dictation: committed words stand
/// whatever else went wrong, a failure with nothing committed leaves the whole
/// clip to the Batch API, and a hypothesis the server never committed stands
/// only when the session ended cleanly.
fn outcome(shared: &Shared) -> Result<Option<String>, String> {
    match (&shared.text, &shared.failure, &shared.provisional) {
        (Some(text), _, _) => Ok(Some(text.clone())),
        (None, Some(failure), _) => Err(failure.clone()),
        (None, None, Some(text)) => Ok(Some(text.clone())),
        (None, None, None) => Ok(None),
    }
}

/// 16 kHz floats as the little-endian bytes `pcm_f32le` describes.
fn audio_frame(samples: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(size_of_val(samples));
    for &sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests;
