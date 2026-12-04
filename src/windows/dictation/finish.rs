//! Finishing a Windows capture: the clip goes to the dictation worker as the
//! job its output stage reads.

use super::*;

/// What a finished capture became.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Submitted {
    /// The clip went to the dictation worker.
    pub job: bool,
    /// The clip was discarded and every sample was exactly zero: the stream
    /// runs but delivers digital silence (#3228).
    pub digital_silence: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn submit_capture(
    capture: &mut DictationCapture,
    ended_at: CaptureInstant,
    tail: Duration,
    engine: &TranscriptionEngine,
    jobs: &SyncSender<OutputJob>,
    events: &mut EventLog,
    pending: &mut usize,
    print: Option<PrintReply>,
    flavour: crate::dictation::DictationFlavour,
    by_shortcut: bool,
    context: crate::windows::context::PendingContext,
    stop_phrase: Option<String>,
    return_to: Option<crate::windows::paste::CaptureWindow>,
    speechmatics: Option<crate::windows::speechmatics::Config>,
    mut session: Option<crate::windows::speechmatics::realtime::Session>,
    fed: usize,
) -> Result<Submitted> {
    let mut submitted = Submitted::default();
    let no_speech = |print: Option<PrintReply>| {
        if let Some(print) = print {
            print.send(PrintedTranscript::NoSpeech);
        }
    };
    match capture.finish_with_tail(ended_at, tail) {
        Finish::Discard => {
            no_speech(print);
            events.dictation(DictationPhase::Discarded, "")?
        }
        Finish::Transcribe(clip) if clip.is_near_silent() => {
            submitted.digital_silence = clip.is_digital_silence();
            no_speech(print);
            events.dictation(DictationPhase::Discarded, "")?
        }
        Finish::Transcribe(mut clip) => {
            let audio_ms = clip.duration_ms();
            // A live session hears the clip's tail here: the capture stopped
            // feeding it at the release. Its thread asks the server for the
            // final words, which the job waits for.
            if let Some(session) = &mut session {
                session.end(clip.live_audio_from(fed));
            }
            let stream = clip.take_stream();
            let pause_chunks = clip.take_pause_chunks();
            let samples = clip.into_transcription_samples();
            let recording = crate::history::Recording::keep(&samples);
            let (transcript, language) = if let Some(config) = speechmatics {
                let language = if config.target == "off" {
                    config.source.clone()
                } else {
                    config.target.clone()
                };
                let transcript = match session {
                    Some(session) => DictationTranscript::SpeechmaticsLive {
                        config,
                        session,
                        samples,
                    },
                    // The session never opened: the Batch API answers.
                    None => DictationTranscript::Speechmatics(config, samples),
                };
                (transcript, language)
            } else {
                let language = engine
                    .held_selection()
                    .unwrap_or_else(|| crate::app_settings::transcription_selection().1)
                    .language;
                (
                    DictationTranscript::Local(engine.finish(stream, pause_chunks, samples)?),
                    language,
                )
            };
            let job = OutputJob::Dictation(Box::new(Job {
                context,
                transcript,
                audio_ms,
                language,
                recording,
                print,
                flavour,
                by_shortcut,
                stop_phrase,
                return_to,
            }));
            match jobs.try_send(job) {
                Ok(()) => {
                    *pending += 1;
                    submitted.job = true;
                    events.dictation(DictationPhase::Transcribing, "")?;
                }
                Err(TrySendError::Full(_)) => fail(events, "dictation queue is full")?,
                Err(TrySendError::Disconnected(_)) => {
                    return Err(eyre!("Windows dictation worker is unavailable"));
                }
            }
        }
    }
    Ok(submitted)
}
