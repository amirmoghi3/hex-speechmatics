# Speechmatics Realtime dictation (Windows) — design

Date: 2026-12-04
Status: approved by owner

## Problem

Labs › Speechmatics sends the **finished** dictation clip to the Batch API
(`POST https://eu1.asr.api.speechmatics.com/v2/jobs/`). The transcript arrives
seconds after the shortcut is released, and nothing is shown while speaking:
when Speechmatics is on, `capture.begin_stream` is skipped, so no live stream
runs and the HUD's live-text plate stays empty.

## Goal

- Words appear on the HUD **while speaking**.
- On release, the final text is pasted **immediately** — no file upload, no
  multi-second batch wait.
- Speechmatics Realtime becomes the authoritative transcript for shortcut
  dictation when the lab is on. Batch stays only as a fallback.

Non-goals: Realtime for `/dictations` API clients (they keep the local model),
Realtime on macOS/Linux, diarization, audio events, custom vocabulary.

## Decisions (owner-approved)

1. **Live display:** HUD live-text plate, as the existing Live text feature
   renders it.
2. **Final text:** pasted immediately after release.
3. **Fallback:** if the Realtime session produced **no text at all** (never
   connected, or dropped before any final), the finished clip is sent through
   the existing Batch path instead. If any text arrived, that text is used and
   no Batch request is made — never a duplicate or doubled cost.
4. **Gating:** live text shows whenever Speechmatics is on; it does not require
   Labs › Live text to be on too.

## Architecture

Three new units, each with one job:

### 1. `src/net/speechmatics/websocket.rs` — transport

A blocking WebSocket over the platform's TLS and the computer's proxy.

- `connect(url, key) -> Result<Connection, String>`
  1. `crate::net::proxy_for(url)` (the same answer `net::agent` uses).
  2. With a proxy: TCP to the proxy, `CONNECT host:443 HTTP/1.1`, optional
     `Proxy-Authorization: Basic` from `Proxy::username()/password()`, expect
     `200`. Without one: TCP to the host directly (`connect_timeout`).
  3. TLS with `native_tls::TlsConnector::builder().with_native_roots()` — the
     platform verifier and its roots, as `net::base()` configures ureq.
  4. `tungstenite::client::client_with_config` with a
     `ClientRequestBuilder` carrying `Authorization: Bearer <key>`; then the
     socket goes non-blocking.
- `poll() -> Result<Option<String>, String>`: one non-blocking read; `None`
  when the socket would block. Ping/pong and close frames are handled by
  tungstenite; `Message::Text` becomes `Some`.
- `send_text(&str)`, `send_binary(&[u8])`, `flush()`, `close()`.
- Errors become person-readable strings via the existing
  `crate::net::reason`/`unreachable` vocabulary; the API key never appears in
  an error, a log, or a panic message.
- `tungstenite` is used with `default-features = false, features = ["handshake"]`
  (no TLS crates of its own); `native-tls` is a direct Windows dependency.

### 2. `src/net/speechmatics/realtime.rs` — protocol

Pure logic, no sockets, fully unit-testable.

- `start_recognition(model, source, target) -> Result<Value, String>`:
  `audio_format {type: "raw", encoding: "pcm_f32le", sample_rate: 16000}`,
  `transcription_config {model, language, enable_partials: true,
  max_delay: 1.0}` and, when `target != "off"`, `translation_config
  {target_languages: [target], enable_partials: true}`. Reuses the existing
  `job_config` validation (`MODELS`, `LANGUAGES`, `multilingual`,
  `supports_target`) so the settings UI cannot select an unsupported pair.
- `parse(text) -> Event`: `Started`, `PartialTranscript(String)`,
  `FinalTranscript(String)`, `PartialTranslation(String)`,
  `FinalTranslation(String)`, `Ended`, `Warning(String)`, `Error(String)`,
  `Unknown`. Unknown message types are ignored, never fatal: Speechmatics adds
  messages (`Info`, `AudioAdded`, `LanguageInfo`, `EndOfUtterance`).
- `Transcript` accumulator: keeps final segments and the latest partial, for
  transcription or translation depending on `target`. Exposes
  `partial() -> crate::transcription::engine::Partial` (finals as `stable`,
  the latest partial as `tentative`) and `text() -> Option<String>` (finals
  joined, or the last partial when no final arrived, or `None` when nothing
  did).
- Outbound messages: `force_end_of_utterance()`, `end_of_stream(last_seq_no)`.

### 3. `src/windows/speechmatics/realtime.rs` — session

One thread per dictation, started when the capture becomes intentional.

- `Session::start(config) -> Result<Session, String>`: reads the API key from
  Credential Manager (`windows::speechmatics::read_key`), spawns the thread.
  The thread connects, sends `StartRecognition`, waits for
  `RecognitionStarted`, then loops:
  - drain the audio queue (bounded, ~60 s of 16 kHz f32) into ≤100 ms binary
    `AddAudio` frames, `flush()`;
  - `poll()` and feed events into the accumulator;
  - on `Finish`: send any remaining audio, `ForceEndOfUtterance`,
    `EndOfStream`, then read until `EndOfTranscript` or a 3 s deadline;
  - on `Cancel` or a fatal error: close, mark failure, stop.
  The thread never blocks longer than the poll interval, so it exits within
  ~50 ms of a cancel.
- `feed(&[f32])`: non-blocking; the capture loop calls it and never waits.
  A full queue marks the session failed (the fallback covers it).
- `take_partial() -> Option<Partial>`: the newest change since the last call.
- `finish(remainder: &[f32])`: hands over the clip's tail and moves the
  session into the job.
- `wait(timeout) -> Result<String, String>`: called on the output worker, not
  on the capture loop, so the listener stays responsive.

`Partial` is published through `crate::dictation::live_text::Publisher`, owned
by the Windows capture's `ActiveCapture`, so dropping the recording clears the
plate exactly as it does for a local stream.

## Data flow

```
shortcut press ──▶ capture.start ──▶ Session::start (thread: connect, StartRecognition)
audio chunk ─────▶ capture.ingest ──▶ capture.live_audio_from(fed) ──▶ session.feed
                                   └▶ session.take_partial ──▶ Publisher ──▶ HUD plate
                                   └▶ stop-phrase detector (unchanged API)
shortcut release ▶ limit_stream_to ─▶ feed stops at the clip's limit
release tail ────▶ submit_capture ──▶ session.finish(clip.live_audio_from(fed))
                                   └▶ DictationTranscript::Realtime(config, session, samples)
output worker ───▶ session.wait(3s) ─┬─ Ok(text)  ──▶ existing delivery (paste/copy/History)
                                    └─ Err + no text ─▶ config.recognize(samples)  (Batch)
```

## Changes to existing code

- `src/dictation.rs`: two small read-only accessors in final-clip coordinates —
  `DictationCapture::live_audio_from(start)` (honours `feed_limit`, skips the
  resampler's output delay, includes pre-roll) and
  `DictationClip::live_audio_from(start)`. The existing `#[cfg(test)]
  recorded_from` becomes the test wrapper of the first.
- `src/windows/dictation/phase.rs`: `ActiveCapture` gains `session:
  Option<Session>`, `fed: usize`, `live_text: Option<Publisher>`; `Finishing`
  carries the session forward. Dropping either closes the socket.
- `src/windows/dictation.rs`: where `capture.begin_stream(&engine)` is skipped
  for Speechmatics, start/feed the session instead and publish its partials;
  feed the stop-phrase detector from the same partial.
- `src/windows/dictation/finish.rs`: `DictationTranscript::Realtime` when a
  session ran, the existing `Speechmatics` (Batch) when it never started.
- `src/windows/dictation/output.rs`: await the session; on failure with no
  text, fall back to Batch. `cloud` stays `true`, so mode processing and
  `allow_yolo` behave exactly as they do today.
- Copy: the Labs card summary, `desktop::i18n::speechmatics` in every language,
  the `labs.speechmatics*` registry descriptions, README, and a regenerated
  `site/src/labs.json`.

## Limits and edge cases

- **No key / no network at start:** `Session::start` fails; the capture keeps
  the Batch path. One info log naming the reason, no key.
- **Drop mid-session:** finals so far are used; nothing is re-sent.
- **Silence:** session completes with no text → the existing
  `EMPTY_TRANSCRIPT_ERROR` path, no Batch request.
- **Cancel:** session dropped, socket closed, plate cleared, nothing pasted.
- **Long captures:** Hex's 30-minute cap stays; Realtime's own limits (48 h
  session, 1 h idle) are far beyond it. A `duration_limit_exceeded` warning is
  logged and treated as a failure only when no text arrived.
- **Audio rate:** the capture's 16 kHz f32 is sent as-is (`pcm_f32le`), the
  same audio the Batch WAV carries.
- **Queue bound:** ~60 s of audio; overflow fails the session so the fallback
  can recover the whole clip rather than paste a gap.
- **Privacy:** no audio is retained by Hex; the event log records phase and
  timings only, never dictated words, exactly as today.

## Testing

- Unit (`src/net/speechmatics/realtime/tests.rs`): `StartRecognition` JSON for
  each model/language/translation combination; event parsing for every message
  type including unknown ones; accumulator spacing, partial-vs-final, and the
  translation path; `text()` returning the last partial when no final arrived.
- Unit (`websocket`): CONNECT request formatting with and without proxy
  credentials (string-level, no network).
- Unit (`src/dictation.rs` tests): `live_audio_from` honours `feed_limit`,
  skips the resampler delay, and returns the clip's remainder after a finish.
- Loopback integration test: a fake Realtime server on 127.0.0.1 (plain WS, no
  TLS) drives `Session` through start → audio → partial → final →
  `EndOfTranscript`, and through a mid-session drop that must report failure
  with no text so the Batch fallback is chosen.
- Manual, with a real key: HUD text while speaking; paste within ~1 s of
  release; translation pair; airplane-mode fallback to Batch.

## Verification commands

```sh
cargo clippy --locked --bin hex -- -D warnings
scripts/check net::speechmatics windows::speechmatics dictation
HEX_UPDATE_LABS_JSON=1 scripts/check labs::web
```
