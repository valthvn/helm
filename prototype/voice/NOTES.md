# PROTOTYPE: is a local voice around a subscription brain fast enough?

Measured 2026-12-23 on a 4-core Intel Alder Lake-N, 7.4 GB RAM. Speech input was synthesised, not a real microphone.
Chain: Parakeet Ultra Q8 (Zeron's `zeron-voice`), Claude Code kept open with fake `list_tasks` / `start_task` tools, Piper `fr_FR-upmc-medium` (Pierre).

| Stage | Measured |
| --- | --- |
| End-of-speech silence | 0.6 s, assumed, not measured |
| Speech to text, model kept loaded | 0.4 to 1.3 s |
| Speech to text, model reloaded each turn (end-to-end run) | 0.9 to 2.8 s |
| Claude, first full sentence (Haiku / Sonnet low / Opus low) | 0.6-1.4 / 0.6-1.4 / 0.5-2.7 s |
| Text to speech, first audio | about 0.1 s |
| End to end, Sonnet low, model reloaded | 2.6, 2.9, 4.8, 6.0 s |

Verdict: viable. Speech to text is the slowest local stage, so transcribe while the person is still talking.
Findings: Nemo needs a tool to stop a task; "GitHub" was heard as "J-Hub", so the recogniser needs a vocabulary pass.
Not tested: a real microphone, noise, echo, end-of-turn detection, Codex as the brain, speed while agents are running.

Paths are hard-coded to `~/.cache/helm-voice-test`, which holds the model and the built recogniser.
