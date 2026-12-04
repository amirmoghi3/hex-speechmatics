# sphex: Windows dictation and translation with the Speechmatics API

**sphex** is a fork of [Hex](https://github.com/anomalyco/hex) for Windows x64.
Use your dictation shortcut to turn speech into text or paste a translation into
the active window. Speechmatics dictation needs an internet connection and your
own API key, with no local speech model download.

[Download sphex for Windows x64](https://github.com/amirmoghi3/hex-speechmatics/releases/latest/download/sphex.exe)

## Set up Speechmatics

### 1. Create a Speechmatics account

1. Open the [Speechmatics Portal](https://portal.speechmatics.com/) and click
   **Sign up**. If you already have an account, sign in and skip to step 2.
2. Enter your name and email and click **Continue**, or sign up with **Google**
   or **GitHub**. If you sign up by email, follow the verification link in your
   inbox.

![Speechmatics sign-up form with email, Google, and GitHub options](docs/images/sphex-speechmatics-sign-up.png)

### 2. Create and copy an API key

1. In the portal sidebar, open **Projects → API keys** for your active project.
   See the [official API key guide](https://docs.speechmatics.com/administration/api-keys#create-an-api-key)
   for the current portal steps.
2. Click **Create new key**, give it a name such as `sphex`, then click
   **Generate new key**.
3. Copy the key value before closing the dialog. Speechmatics shows it only
   once. Keep it private; you'll paste it into sphex next.

### 3. Add the key to sphex

1. Quit any running copy of Hex, then install and open **sphex**.
2. Choose **Speechmatics** during setup, or open **Settings → General →
   Speech model** and click **Speechmatics** in the upper-right corner.

   ![Speechmatics button in the upper-right corner of the sphex speech model picker](docs/images/sphex-speech-model-picker.png)

3. In **Settings → Labs → Turned on → Speechmatics**, paste the key into the
   **API key** field and click **Save**. Windows Credential Manager stores the
   key for your Windows account.

   ![Speechmatics card in sphex Labs showing the API key field and Save button](docs/images/sphex-speechmatics.png)

4. Choose **Enhanced** (recommended) or **Standard** and set your **Source
   language**. Leave **Target language** set to **Off** for dictation, or choose
   a supported language for translation. **Melia 1** and **Oak 1** transcribe
   multilingual audio without requiring a source-language selection.
5. Try your dictation shortcut in a text editor. While you speak, sphex streams
   the audio to Speechmatics and shows the words on the dictation indicator;
   when you let go, the transcription or translation is pasted right away. If a
   live session drops before it hears anything, sphex sends the finished clip to
   the Speechmatics Batch API instead, so the dictation is not lost.

## Speechmatics language support

| Language | Dictation | Speechmatics translation |
| --- | --- | --- |
| Persian (Farsi) | Yes | — |
| Arabic | Yes | — |
| French | Yes | French ↔ English |
| Mandarin Chinese | Yes | Mandarin ↔ English |
| Cantonese Chinese | Yes | — |

The app filters translation targets to supported pairs. See the full
[Speechmatics language list](https://docs.speechmatics.com/speech-to-text/languages).
Speechmatics can retain submitted audio and transcripts for up to seven days.
Choose a local model in **General → Speech model** to switch back to on-device
dictation. Local features may still require a local model.

## Build the Windows installer

From a Visual Studio Developer PowerShell with MSVC, the Windows SDK, CMake,
Inno Setup 6, and the stable Rust MSVC toolchain:

```powershell
.\packaging\windows\build-sphex.ps1 -Version 1.0.0
```

## About upstream Hex

<a href="https://opencode.ai"><picture><source media="(prefers-color-scheme: dark)" srcset="https://opencode.ai/brand/badges/opencode-built-with-g-dark-20.svg"><img alt="Built with OpenCode" src="https://opencode.ai/brand/badges/opencode-built-with-g-light-20.svg" height="20" /></picture></a>

Hex is local voice dictation for Mac, Windows and Linux. Hold a key, speak, and
it pastes.

## How it works

- hold the shortcut, speak, then let go
- Hex transcribes on your device and pastes into whatever app you're in
- the first run downloads a speech model; after that nothing leaves your machine
- experimental features live in Labs, at the bottom of the sidebar

## What it does

- hold the shortcut to dictate, or set Shortcut mode to Tap to start and stop
  with a press
- the text lands at the cursor in whatever app you're in
- Option-Shift-V pastes the last dictation again (Ctrl-Alt-V on Windows and Linux)
- History keeps your dictations, searchable, for 7 days by default
- Output runs every dictation through steps you choose (word replacements,
  built-in cleanups, your own scripts, an optional OpenCode rewrite), with
  different steps per app or website
- Vocabulary is one list of names Hex should know; Whisper and Qwen3-ASR read
  it while transcribing, Parakeet models read it with Labs › Vocabulary help
  on, and the OpenCode rewrite uses it
- Annotate records the screen while you draw and talk, on macOS, Linux and
  Windows (GNOME Wayland needs Labs › Annotate on GNOME)
- an authenticated local API and the [TypeScript SDK](sdk/typescript/README.md)
  transcribe with the same model, for your own tools
- Meetings records a call and writes the transcript on macOS, Windows and Linux (off by default)

Output and History:

<img src="docs/images/output.png" width="600" alt="Hex output: the steps every dictation runs, a Try box, and different steps per app">

<img src="docs/images/history.png" width="600" alt="Hex history: past dictations, a search field, and one entry's raw transcript, app, processing and model">

## Speech models

Hex downloads one model the first time it runs and transcribes with it on your
machine from then on. On an English system that's Parakeet Unified English: it
writes while you talk, so the text is ready when you let go. Other languages
start with the model recommended for them. That model also serves meetings and
`hex transcribe`.

Settings' picker offers more, among others:

- Parakeet v3: 25 European languages, and it hears which one you speak
- Cohere Transcribe: the fewest wrong words, in 14 languages; a big download
- Whisper large-v3-turbo: almost any language, and it reads your vocabulary
- Qwen3-ASR 0.6B: Chinese and 29 more, and it reads your vocabulary
- SenseVoice Small: Chinese, Japanese, Korean and English; a small download
- Nemotron 3.5 ASR: writes while you talk, in 27 languages
- Granite Speech 5.0: IBM's model, seven languages, with punctuation
- one-language models: ivrit.ai Whisper for Hebrew, GigaAM v3 for Russian,
  NB-Whisper for Norwegian, KB-Whisper for Swedish, QwenCleo-ASR for Egyptian
  Arabic
- more English models: Parakeet v2 and Underdog Bark 3.0

Add a GGUF model of your own with "Add model file…" in the picker.

## Upstream Hex downloads

Stable is the current release. Dev is the newest build of `dev` and updates
itself from the dev channel. The [changelog](https://anoma.ly/hex/changelog)
says what each release changed.

| Platform | Stable | Dev |
| --- | --- | --- |
| macOS (Apple silicon) | [DMG](https://anoma.ly/hex/download/macos-arm64-dmg) | [DMG](https://anoma.ly/hex/download/dev/macos-arm64-dmg) |
| Windows x64 | [Installer](https://anoma.ly/hex/download/windows-x64-setup) | [Installer](https://anoma.ly/hex/download/dev/windows-x64-setup) |
| Windows ARM64 | [Installer](https://anoma.ly/hex/download/windows-arm64-setup) | [Installer](https://anoma.ly/hex/download/dev/windows-arm64-setup) |
| Linux x86_64 | [Executable](https://anoma.ly/hex/download/linux-x64) | [Executable](https://anoma.ly/hex/download/dev/linux-x64) |
| Linux x86_64 (Debian, Ubuntu) | [.deb](https://anoma.ly/hex/download/linux-x64-deb) | [.deb](https://anoma.ly/hex/download/dev/linux-x64-deb) |
| Linux x86_64 (Fedora, openSUSE) | [.rpm](https://anoma.ly/hex/download/linux-x64-rpm) | [.rpm](https://anoma.ly/hex/download/dev/linux-x64-rpm) |
| Linux ARM64 | [Executable](https://anoma.ly/hex/download/linux-arm64) | [Executable](https://anoma.ly/hex/download/dev/linux-arm64) |
| Linux ARM64 (Debian, Ubuntu) | [.deb](https://anoma.ly/hex/download/linux-arm64-deb) | [.deb](https://anoma.ly/hex/download/dev/linux-arm64-deb) |
| Linux ARM64 (Fedora, openSUSE) | [.rpm](https://anoma.ly/hex/download/linux-arm64-rpm) | [.rpm](https://anoma.ly/hex/download/dev/linux-arm64-rpm) |

Or install with:

- Homebrew: `brew install --cask anomalyco/tap/hex`
- AUR: `yay -S hex-bin`
- install script (Linux): `curl -fsSL https://anoma.ly/hex/install-linux.sh | sh`
- Nix (Linux): `nix profile add github:anomalyco/hex`

## Command line

`hex transcribe meeting.m4a` prints a recording's transcript, whether or not
the app is running. It reads WAV, AIFF, CAF, FLAC, MP3, AAC, Ogg, WebM, MKV, and
MP4/M4A/MOV, including a video's soundtrack. The same `hex` controls the
running app (`hex status`, `hex dictation`, `hex settings`); see
[`docs/cli.md`](docs/cli.md).

On macOS the CLI is inside the app. Homebrew links it for you; otherwise link
it somewhere on your `PATH` that you own:

```sh
ln -s /Applications/Hex.app/Contents/MacOS/hex ~/.local/bin/hex
```

Linux and Windows installs put `hex` on your `PATH`.

## MCP server

Hex includes a built-in local Model Context Protocol (MCP) server. `hex mcp`
speaks MCP over stdio and serves the meetings Hex recorded on this machine,
read-only. It runs against Hex's local data without launching the app, needs no
API key, and sends no audio or text anywhere. Its tools are:

- `list_meetings`: recorded meetings, newest first
- `search_transcripts`: stemmed, fuzzy, BM25-ranked search over transcripts and notes
- `get_transcript`: a meeting as You/Them turns, optionally one time range or speaker
- `get_meeting_notes`: the stored title and summary, when there is one
- `get_chapters`: the topics a meeting moved through, when it has chapters

Each meeting is also a `hex-meeting://<meeting_id>` resource holding its
metadata, notes, and transcript as Markdown. Point an MCP client at it:

```json
{
  "mcpServers": {
    "hex": { "command": "hex", "args": ["mcp"] }
  }
}
```

The tools share their queries with `hex meetings`; see
[`docs/transcript-cli.md`](docs/transcript-cli.md) and
[anoma.ly/hex/mcp](https://anoma.ly/hex/mcp).

More docs are in [`docs/`](docs/README.md).

## Contributing

We don't take pull requests. [Open an issue](https://github.com/anomalyco/hex/issues/new/choose)
describing the bug or idea, and our agents usually turn it around fast.
Diagnoses, redacted logs, or diff snippets are welcome in the issue; if your
analysis shapes the fix, we credit you in the pull request that lands it.

MIT licensed.
