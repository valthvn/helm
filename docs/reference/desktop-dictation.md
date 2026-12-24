# Desktop dictation

Settings → Voice downloads Parakeet Ultra (Moondream's post-trained NVIDIA Parakeet TDT 0.6B v3) for this device and enables the composer microphone. The optional Q8_0 GGUF download is **740,363,168 bytes**, derived from the pinned model list, and is independent of the chat's engine host. Two more models can be downloaded beside it: Cohere Transcribe 2 Nano (Q6_K, 420,820,000 bytes) and Cohere Transcribe 2 (Q6_K, 1,838,045,568 bytes), each with a 26,693,632-byte language-ID model. Turn off hides dictation without deleting the model; Remove model disables it and removes the local cache.

Dictation is hold to talk: hold the microphone (or Enter/Space while it is focused) or the **Hold to dictate** shortcut, rebindable in Settings → Voice (default Cmd/Ctrl+D), and release to transcribe. Releasing outside the microphone still counts; for the shortcut, letting go of its key or any of its modifiers ends the hold, since macOS does not deliver key-up for Command chords. A release within 300 ms is treated as a tap and explains hold to talk instead of transcribing. Assistive-technology Click cannot hold, so it starts and then finishes. Recording is limited to one minute. Release transcribes locally into the selected draft range. It never invokes an agent or submits on its own. Explicit Send waits for finalization, then follows the normal Send/Queue path once. If no speech is recognized, the composer explains this and preserves the draft without sending. Esc cancels; cancelling or a failed/timed-out finalization never sends. Microphone permission is requested on first use; if the permission dialog takes focus, retry after granting permission.

No model translates. Parakeet Ultra detects the spoken language itself among Bulgarian, Croatian, Czech, Danish, Dutch, English, Estonian, Finnish, French, German, Greek, Hungarian, Italian, Latvian, Lithuanian, Maltese, Polish, Portuguese, Romanian, Russian, Slovak, Slovenian, Spanish, Swedish and Ukrainian. The Cohere models speak Arabic, Chinese, Dutch, English, French, German, Greek, Italian, Japanese, Korean, Polish, Portuguese, Spanish and Vietnamese; from four seconds of speech they detect the language themselves, and below that the language-ID model picks among the system's preferred languages they speak (English when there is none), so a short clip never comes out in a language its speaker doesn't use. With a Cohere model, Settings → Voice offers to leave out hesitations (fillers, repeated words, false starts); off by default. Technical names may need correction, especially in mixed-language speech.

No audio files are created by production dictation. Audio stays in a bounded, transient buffer on the desktop running the UI; it is not attached, logged, synchronized or sent to the coding-agent host. Dictated text is an ordinary editable draft and is handled like typed text. Model downloads contact Hugging Face; transcription does not use the network unless a voice service was chosen to listen (see below).

## Implementation and limits

`zeron-voice` owns downloads, model integrity, CPAL capture, anti-aliased conversion of device-rate audio to 16 kHz, a capture thread, and a single background transcription worker. `zeron-ui::dictation` owns permissions, local settings and the small transcription event interface. Composer inputs own draft-range/generation protection and grouped undo. Typing on during a dictation is fine: the words land at the caret as the draft then stands (one undo step), after any IME composition ends. Another chat, a queued draft replacing this one, the draft sent or cleared, focus leaving the composer or the window going inactive end the session. Attachments retain their existing behavior.

Capture starts as soon as permission and the audio device allow, independently of background model verification/loading. “Listening” is emitted once the microphone delivers its first real sound (or after 600 ms of a silent room), since words said before it are lost; there is no hover prewarming. Stop closes capture and retains the bounded audio buffer until the model is ready, within the finalization deadline. A load failure closes capture before reporting failure. The production adapter performs offline final transcription on Stop. No live partials or native streaming are advertised. Editor partial-result behavior is tested through a deterministic adapter. Audio is capped at 60 seconds. Finalizing is due 30 seconds after Stop plus as long again as the recording (three times for a model slow on this computer); past it the person is told, and words that still come land. Cancelling stops the whole session: capture (its loop checks every 10 ms, independently of model loading), and a decode under way, the model's and language ID's, through transcribe.cpp's cancel token, one per session, so the worker is free at once; results that still come are dropped. One worker keeps native work bounded and rejects overlapping sessions until it returns. Weights stay loaded after a dictation for the time chosen in Settings → Voice (Instant, 15 seconds, 1 minute, 5 minutes by default, 15 minutes, 1 hour or Always), and go at once when the model is switched or removed. Settings refuses removal while capture, loading, or inference is still active; a model load can't be interrupted, so after cancelling one, retry removal once it returns.

Pinned runtime: `transcribe-cpp = 0.6.0` (transcribe.cpp on ggml, built from source with CMake), Metal on macOS, CPU elsewhere (an AVX2/FMA floor on x86-64, set in the repository's `.cargo/config.toml`, checked at run time before a model loads); `cpal = 0.17.3`, `rubato = 0.16.2`. The model list and conversion attribution are in `crates/voice/models.json` and `crates/voice/NOTICE.md`. Files are hashed once, as they download; a `verified` marker names each file's SHA-256, and loads trust it; a stopped download keeps the files that match and resumes. Parakeet v3's and Cohere Transcribe 03-2026's old folders are removed at launch. Whoever dictated with Cohere Transcribe 03-2026 gets Cohere Transcribe 2 downloaded in the background, with a notice that can cancel it; until it is ready, dictation uses Parakeet Ultra if it is installed, and otherwise says the download is under way. A download that fails or is cut short by quitting is tried again at the next launch; one cancelled isn't: dictation goes to another installed model, or off. Downloading a model never stops dictating with one already installed.

Release targets are macOS arm64, Linux x86_64/aarch64 and Windows x86_64. Linux CI installs ALSA headers and CMake. macOS uses AVFoundation only for permission, and its bundle includes microphone usage text and the hardened-runtime audio-input entitlement. Real-model inference, desktop UI, packaging and physical-microphone validation are separate checks; the PR records the platform evidence. iOS does not depend on this crate.

On Windows, microphone access for desktop apps must be enabled in the system privacy settings. On Linux, the selected ALSA input must be available to the user and the audio server. Settings → Voice lists available inputs and refreshes while visible; a disconnected selection falls back to the system default. Test built-in, USB and Bluetooth microphones on the target OS: a synthetic WAV test cannot establish permission, device routing or capture behavior.

Linux releases dynamically link the system ALSA runtime (`libasound.so.2`). It is required even with dictation disabled or in headless mode; no audio device or microphone permission is needed to run the engine. Both Linux installers check executable startup before activating an installation. The updater also checks a staged binary before replacing the active version.

## Verification

Deterministic editor fixtures cover partial replacement, Unicode, undo/redo, failure, stale events, cancellation, Send finalization, queue editing, navigation, focus and input-request takeover. `cargo test -p zeron-voice` covers pinned manifest shape/size, cancellation, corrupt cache rejection, and deterministic capture/load barriers for Stop, cancellation, failure, device startup, recording limits, and busy admission. The `verify` example runs explicitly supplied synthetic/public PCM16 WAV files and prints transcripts/timings for development only; production never prints transcripts.

For native startup timing, launch a development bundle with `RUST_LOG=info,zeron_ui::dictation=debug`. The `activation_to_listening_ms` field measures from composer dictation activation to the UI entering Listening, including permission waiting and the 40 ms event polling cadence. It contains no audio or transcript; display presentation may follow on the next frame. Measure cold and cached model runs separately.

Real-model verification is an explicit development check using the `verify` example and external synthetic/public WAV files. Routine CI does not download the model or retain speech fixtures in the repository.

Future mobile implementation is scoped in the [PR #591 handoff](https://github.com/zeronsh/zeron/pull/591#issuecomment-5869764738), including native capture, lifecycle cancellation, mobile inference benchmarks, UTF-16/UTF-8 selection handling and preservation of iOS delivery modes.

See the task evidence under `/Users/gaelcado/zeron/evidence/voice/` for actual runtime transcripts, hardware measurements and native build captures. Standalone synthetic model accuracy is distinct from a live microphone test.

## ZGX

ZGX has the same dictation as a feature of the app (`apps/zgx/src/dictation.rs`, `ui/screens/chat/dictation.luau`, Settings → Voice), with the same `zeron-voice` model cache. It runs in the window: the engine has no part in it.

## Talking to Nemo

Holding the microphone on Nemo's card, or its shortcut (Settings → Voice), records with the same capture and models as dictation, with `nemo` as its target (`ui/screens/shell/call.luau`). What was heard shows for 2.5 seconds and can be cancelled, then it goes to Nemo's conversation as a message. It works with dictation off, as long as a model is installed.

`apps/zgx/src/nemo_reply.rs` follows the answer to that message as it is written, and `apps/zgx/src/speech.rs` gives it to `zeron_voice::speaking`, which says each sentence once it is complete. Piper runs as a separate program, kept open between sentences and closed after five minutes without any. Speaking to Nemo again stops them.

French and English each have several voices (`crates/voice/voices.json`), about 65 MB each, with Piper once (about 25 MB). Settings → Nemo and their voice plays a short clip of each before any download, and keeps Nemo to one language if the person wants (`SetNemoLanguage` tells the agent they run on too); without a voice Nemo answers in writing. `cargo test -p zeron-voice` covers sentences, order, stopping and failures with a captured output; the ignored test `speaking` says recorded requests' answers with the real models and recognises what came out.

## Voice services

Settings → Nemo and their voice → Voice services lets a service listen, speak, or both, in place of this computer, with the person's own key (`crates/voice/src/cloud.rs`, `apps/zgx/src/voice_services.rs`). Recordings then leave the computer for the one that listens, for Nemo and for dictation; the text of Nemo's answers leaves it for the one that speaks.

| | Listens | Speaks |
|---|---|---|
| Gemini | `gemini-transcribe-1` | `gemini-3.8-flash-lite-tts` |
| xAI | `grok-voice-transcribe-2.0` | `/v1/tts` |
| OpenAI | `gpt-transcribe` | no: its endpoint shuts down on 6 January 2027 |
| ElevenLabs | `scribe_v3` | `eleven_flash_v2_5` |

A key is tried with a request that costs nothing before it is kept, in `voice-keys.json` in Helm's data folder, readable by this person only. It is never given back to the interface or logged. Gemini is asked not to store what it receives (`store: false`); the other services follow the settings of the person's account there.

When a service that listens doesn't answer, the installed model hears the same recording; when one that speaks doesn't, the installed voice says the same sentence. Nemo says so once, and the service is asked again after two minutes. Without a model or a voice installed, the reason is shown. `cargo test -p zeron-voice` checks the requests and the failures against a service played by the test; no test calls a real one.

## The open call with Nemo

**Call Nemo** (his card, his conversation, or its shortcut, Settings → Shortcuts) opens the microphone until hanging up. `apps/zgx/src/call.rs` runs the call for the app and `zeron_voice::call` does the work: `ear.rs` takes Nemo's own voice out of what the microphone hears, finds where a sentence begins, and ends it after 700 ms of silence; the dictation model, kept loaded for the length of the call, turns it into words while it is being said (`draft.rs`): every 2.4 seconds of new sound is recognised, the words that end well before the edge are kept, and only the rest is left for the end. A pause of 200 ms already starts the last piece. Models that give no word times (Cohere's) keep whole stretches of at least six seconds between pauses instead. Nothing is recorded to disk, and muting closes the microphone.

What was heard goes to Nemo at once, or with what follows when the person is already speaking on. It stays on the screen and can be cancelled until Nemo answers: that stops them. Speaking over Nemo stops his voice, and the new message reaches him at once rather than after his answer.

As the call starts, and each time the person begins to speak, the app asks the engine to have the agent Nemo runs on ready (`OpenNemo` with `speaking`), on the conversation it had, and starts Piper. When Nemo has said nothing 1.6 seconds after a request went, a few words ("Je regarde.") say it was heard.

The echo canceller needs to know how late the echo comes, which changes from one computer to another, so `ear.rs` measures it from the first words Nemo says. Until then the microphone's sound is ignored while he speaks: he can't be interrupted by voice in the first moments of the first call, but never answers himself. With headphones there is no echo, and none is looked for further.

When Nemo asks for permission he asks aloud. Only a plain yes or no, said after the question began, answers it, and only for that request; anything else goes to him as an ordinary message. Hanging up stops no task.

`cargo test -p zeron-voice` covers the ear with recorded speech in a simulated room (echo 5 to 350 ms late, knocks, headphones) and the call with a scripted microphone. A real microphone and real loudspeakers are a separate check.

## Technical words

`zeron_voice::words` puts right what speech models write for common technical words ("J-Hub" for GitHub, "cloud code" for Claude Code), in calls and in dictation. It replaces only words it knows. The person adds their own in Settings → Voice, one on each line, with what they are misheard as after an equals sign if needed (`Zeron = zero rond`); those are also found by their sound, in French or English.

## What happens to tasks

During a call, what happens to tasks is said aloud, once nobody has spoken for 1.2 seconds (8 when a question waits for its answer, which is then asked again). Tasks that end together are said together. Nemo tells about the tasks they started in their own words: the engine writes to their conversation (`delegated-…`), and `nemo.reports` gives the window what they answered. The others get a ready-made sentence from `src/speech.rs`. `NemoTells` says which are which.

Outside a call nothing is said. The window plays a sound and posts a system notification (`ui/screens/settings/chimes.luau`), which opens the task and offers to call Nemo when clicked. With no window open, the engine posts it (`crates/engine/src/desktop_notify.rs`) and a click opens Helm: on Linux through `notify-send`, not on Windows yet. Sounds and notifications are turned off in Settings → Notifications.

## Measuring the wait

`HELM_ADE_VOICE_MODELS=<folder> cargo test -p zeron-voice --release --lib -- latency_of --include-ignored --nocapture` says seven requests to a call at the pace of speech, and gives the time from the last word to the words being known and the time to make the first sentence into sound.

Measured in December 2026 on a four-core laptop (Intel N-series, 7.4 GB), with Parakeet Ultra, Piper and Sonnet at low effort. The local parts and the brain were timed separately, so the total is their sum:

| | Nemo alone | Three agents working |
|---|---|---|
| Last word to words known | 0.98 s, most 1.79 s | 1.14 s, most 2.25 s |
| Message to the brain's first sentence | 1.25 s, most 1.82 s | 1.62 s, most 4.01 s |
| First sentence into sound | 0.23 s | 0.24 s |
| **Total, from the medians** | **about 2.5 s** | **about 3.0 s** |

The speech models take about 1.1 GB during a call, of which 0.7 GB is the model file the system can drop. The engine, Nemo and three Claude agents take about 320 MB more.
