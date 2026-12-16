import type { EnvironmentId } from "@t3tools/contracts";
import type { Bot, BotVoiceCallStatus } from "@t3tools/tasks-contracts/v1";
import { useGT } from "gt-react";
import {
  CircleAlertIcon,
  MicIcon,
  PhoneOffIcon,
  PlayIcon,
  RotateCcwIcon,
  SettingsIcon,
  SquareIcon,
  Volume2Icon,
} from "lucide-react";
import { useEffect, useId, useMemo, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";

import { BotAvatar } from "../botData.tsx";
import { ErrorDetails } from "../../../../../apps/web/src/components/errors/ErrorDetails.tsx";
import { Button } from "../../../../../apps/web/src/components/ui/button.tsx";
import { readTasksWebClient } from "../../environmentApi.ts";
import { createAudioPlayback } from "./playback.ts";
import { startVoiceCallCapture } from "./capture.ts";
import {
  VoiceCallController,
  type CallErrorState,
  type CallPhase,
  type VoiceCallState,
} from "./callController.ts";

type GT = ReturnType<typeof useGT>;

function phaseLabel(phase: CallPhase, gt: GT): string {
  switch (phase) {
    case "connecting":
      return gt("Connecting…");
    case "listening":
      return gt("Listening…");
    case "processing":
      return gt("Processing audio…");
    case "thinking":
      return gt("Thinking…");
    case "playing":
      return gt("Speaking…");
    case "ready":
      return gt("Ready to talk");
    case "unavailable":
      return gt("Voice call unavailable");
  }
}

function avatarState(phase: CallPhase) {
  switch (phase) {
    case "processing":
    case "thinking":
    case "playing":
      return "working" as const;
    case "unavailable":
      return "attention" as const;
    case "ready":
      return "done" as const;
    default:
      return "idle" as const;
  }
}

function emptyHint(phase: CallPhase, botName: string, gt: GT): string {
  switch (phase) {
    case "connecting":
      return gt("Checking that {name} can hear and speak…", { name: botName });
    case "unavailable":
      return gt("Voice calls need speech recognition and a voice. Set them up in Voice settings.");
    case "listening":
      return gt(
        "Say something to {name}. Pause when you finish to send, or end the turn yourself.",
        {
          name: botName,
        },
      );
    case "processing":
      return gt("Turning your speech into a message…");
    case "thinking":
      return gt("{name} is thinking…", { name: botName });
    case "playing":
      return gt("{name} is replying…", { name: botName });
    case "ready":
      return gt("Tap Speak again when you want to continue.");
  }
}

interface ErrorCopy {
  readonly title: string;
  readonly description: string;
  readonly settings?: boolean;
  readonly close?: boolean;
  readonly detail: boolean;
}

function errorCopy(error: CallErrorState, gt: GT): ErrorCopy {
  const detail = error.detail !== null;
  switch (error.code) {
    case "harness_busy":
      return {
        title: gt("The bot is busy"),
        description: gt(
          "This bot is already working on another turn. Wait for it to finish, or keep talking in the chat.",
        ),
        detail,
      };
    case "voice_model_missing":
      return {
        title: gt("A voice is missing"),
        description: gt(
          "Install Piper and a voice model, or add an OpenAI API key in Voice settings.",
        ),
        settings: true,
        detail,
      };
    case "voice_no_speech":
      return {
        title: gt("No speech detected"),
        description: gt("Try again and speak a little closer to the microphone."),
        detail,
      };
    case "voice_timeout":
      return {
        title: gt("The bot took too long"),
        description: gt("Your message is still in its chat. Try calling again."),
        detail,
      };
    case "voice_invalid_audio":
      return {
        title: gt("The recording couldn't be used"),
        description: gt("Try again and speak for a few seconds."),
        detail,
      };
    case "voice_unavailable":
      return {
        title: gt("The voice call failed"),
        description: gt(
          "Try again. If it keeps failing, check that the bot's provider is working.",
        ),
        detail,
      };
    case "bot_not_found":
      return {
        title: gt("This bot no longer exists"),
        description: gt("Close the call and return to the chat."),
        close: true,
        detail,
      };
    case "microphone_permission":
      return {
        title: gt("Microphone access is blocked"),
        description: gt(
          "Allow the microphone for Helm in your system or browser settings, then try again.",
        ),
        detail,
      };
    case "microphone_unsupported":
      return {
        title: gt("Voice calls aren't available here"),
        description: gt(
          "This browser or connection can't record with microphone processing. Use HTTPS, localhost, or the desktop app.",
        ),
        detail,
      };
    case "microphone_not_found":
      return {
        title: gt("No microphone found"),
        description: gt("Connect a microphone and try again."),
        detail,
      };
    case "microphone_busy":
      return {
        title: gt("The microphone couldn't start"),
        description: gt("Close other apps using it and try again."),
        detail,
      };
    case "microphone_disconnected":
      return {
        title: gt("The microphone disconnected"),
        description: gt("Reconnect it and try again."),
        detail,
      };
    case "microphone_processing":
    case "microphone_unavailable":
      return {
        title: gt("The microphone couldn't be used"),
        description: gt("Try again. If it keeps failing, check your microphone input."),
        detail,
      };
    case "playback_failed":
      return {
        title: gt("The reply couldn't be played"),
        description: gt("You can read the reply above and speak again."),
        detail,
      };
    default:
      return {
        title:
          error.source === "status"
            ? gt("Couldn't check the call")
            : gt("The call ran into a problem"),
        description: gt("Try again."),
        detail,
      };
  }
}

function sttIssueDescription(status: BotVoiceCallStatus, gt: GT): string {
  if (status.stt.state === "missing-model")
    return gt("Download a speech recognition model in Voice settings before calling.");
  if (status.stt.state === "unsupported")
    return (
      status.stt.message ??
      gt("This computer can't transcribe speech. Choose another speech setup in Voice settings.")
    );
  return (
    status.stt.message ??
    gt("Speech recognition is unavailable right now. Check Voice settings and try again.")
  );
}

function ttsIssueDescription(status: BotVoiceCallStatus, gt: GT): string {
  if (status.tts.provider === "local") {
    if (status.tts.reason === "missing-piper-binary")
      return gt("Install Piper or set its path in Voice settings.");
    if (status.tts.reason === "missing-piper-model")
      return gt("Add a Piper voice model in Voice settings.");
    if (status.tts.reason === "missing-piper-config")
      return gt("Set the Piper config path in Voice settings.");
    return status.tts.message ?? gt("Install Piper and a voice model in Voice settings.");
  }
  if (status.tts.reason === "missing-key")
    return gt("Add an OpenAI API key in Voice settings, or use local Piper.");
  return (
    status.tts.message ??
    gt("OpenAI text to speech is unavailable right now. Check Voice settings and try again.")
  );
}

function StatusIssues({
  status,
  onOpenSettings,
  onRetry,
}: {
  readonly status: BotVoiceCallStatus;
  readonly onOpenSettings: () => void;
  readonly onRetry: () => void;
}) {
  const gt = useGT();
  const issues: Array<{ key: string; title: string; description: string }> = [];
  if (status.stt.state !== "ready")
    issues.push({
      key: "stt",
      title: gt("Speech recognition isn't ready"),
      description: sttIssueDescription(status, gt),
    });
  if (status.tts.state !== "ready")
    issues.push({
      key: "tts",
      title: gt("The bot's voice isn't ready"),
      description: ttsIssueDescription(status, gt),
    });
  if (issues.length === 0) return null;
  return (
    <div className="flex flex-col gap-3 rounded-2xl border border-border/70 bg-warning-surface p-4 text-sm text-warning-foreground">
      {issues.map((issue) => (
        <div key={issue.key} className="flex items-start gap-2.5">
          <CircleAlertIcon className="mt-0.5 size-4 shrink-0" aria-hidden />
          <div className="min-w-0">
            <p className="font-medium">{issue.title}</p>
            <p className="mt-0.5 text-muted-foreground">{issue.description}</p>
          </div>
        </div>
      ))}
      <div className="flex flex-wrap gap-2">
        <Button size="sm" onClick={onOpenSettings}>
          <SettingsIcon />
          {gt("Voice settings")}
        </Button>
        <Button size="sm" variant="outline" onClick={onRetry}>
          <RotateCcwIcon />
          {gt("Check again")}
        </Button>
      </div>
    </div>
  );
}

function CallErrorPanel({
  error,
  onOpenSettings,
  onClose,
}: {
  readonly error: CallErrorState;
  readonly onOpenSettings: () => void;
  readonly onClose: () => void;
}) {
  const gt = useGT();
  const copy = errorCopy(error, gt);
  return (
    <div
      role="alert"
      className="flex flex-col gap-2 rounded-2xl border border-border/70 bg-muted/60 p-4 text-sm"
    >
      <div className="flex items-start gap-2.5">
        <CircleAlertIcon className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />
        <div className="min-w-0 flex-1">
          <p className="font-medium text-foreground">{copy.title}</p>
          <p className="mt-0.5 text-muted-foreground">{copy.description}</p>
          {copy.detail && error.detail ? (
            <div className="mt-1.5">
              <ErrorDetails detail={error.detail} />
            </div>
          ) : null}
        </div>
      </div>
      {copy.settings || copy.close ? (
        <div className="flex flex-wrap gap-2">
          {copy.settings ? (
            <Button size="sm" onClick={onOpenSettings}>
              <SettingsIcon />
              {gt("Voice settings")}
            </Button>
          ) : null}
          {copy.close ? (
            <Button size="sm" variant="outline" onClick={onClose}>
              {gt("Close the call")}
            </Button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

function CallBody({
  state,
  bot,
  onOpenSettings,
  onClose,
  onEndTurn,
  onSpeakAgain,
  onStopPlayback,
  onResumePlayback,
  onRefreshStatus,
}: {
  readonly state: VoiceCallState;
  readonly bot: Bot;
  readonly onOpenSettings: () => void;
  readonly onClose: () => void;
  readonly onEndTurn: () => void;
  readonly onSpeakAgain: () => void;
  readonly onStopPlayback: () => void;
  readonly onResumePlayback: () => void;
  readonly onRefreshStatus: () => void;
}) {
  const gt = useGT();
  const titleId = useId();
  const botName = bot.agent.name;
  const statusReady = state.status?.stt.state === "ready" && state.status?.tts.state === "ready";
  const unavailableStatus =
    state.phase === "unavailable" && state.status !== null && !statusReady ? state.status : null;
  const error = state.statusError ?? state.error;
  const listening = state.phase === "listening";
  const playing = state.phase === "playing";
  const busyTurn =
    state.phase === "processing" || state.phase === "thinking" || state.phase === "playing";
  const readyToRetry =
    state.phase === "ready" && statusReady && error !== null && error.source === "microphone";

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby={titleId}
      className="fixed inset-0 flex items-center justify-center p-3 sm:p-6 [-webkit-app-region:no-drag]"
      style={{ zIndex: 120 }}
    >
      <div
        aria-hidden
        className="fixed inset-0"
        style={{
          backgroundColor: "var(--helm-backdrop)",
          backdropFilter: "var(--helm-glass-filter)",
          WebkitBackdropFilter: "var(--helm-glass-filter)",
        }}
      />
      <div
        className="dialog-glass relative flex max-h-[min(44rem,100dvh-1.5rem)] w-full max-w-2xl flex-col overflow-hidden rounded-3xl border text-foreground"
        style={{ zIndex: 1 }}
      >
        <div className="flex items-center gap-4 border-b border-border/60 px-5 py-4 sm:px-6">
          <div className="flex size-16 shrink-0 items-center justify-center rounded-2xl bg-muted/50">
            <BotAvatar
              id={bot.agent.id}
              appearance={bot.appearance}
              state={avatarState(state.phase)}
              size={50}
            />
          </div>
          <div className="min-w-0 flex-1">
            <h2 id={titleId} className="truncate text-lg font-semibold">
              {botName}
            </h2>
            <p
              role="status"
              aria-live="polite"
              className="mt-0.5 flex items-center gap-1.5 text-sm text-muted-foreground"
            >
              {state.phase === "listening" ? (
                <MicIcon className="size-3.5 shrink-0" aria-hidden />
              ) : state.phase === "playing" ? (
                <Volume2Icon className="size-3.5 shrink-0" aria-hidden />
              ) : null}
              {phaseLabel(state.phase, gt)}
            </p>
          </div>
        </div>

        <div className="scrollbar-gutter-both flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-5 py-4 sm:px-6">
          {unavailableStatus ? (
            <StatusIssues
              status={unavailableStatus}
              onOpenSettings={onOpenSettings}
              onRetry={onRefreshStatus}
            />
          ) : null}
          {error ? (
            <CallErrorPanel error={error} onOpenSettings={onOpenSettings} onClose={onClose} />
          ) : null}
          {state.autoplayBlocked ? (
            <div
              role="alert"
              className="flex flex-col gap-2 rounded-2xl border border-border/70 bg-muted/60 p-4 text-sm"
            >
              <p className="font-medium text-foreground">
                {gt("Your browser blocked audio playback")}
              </p>
              <p className="text-muted-foreground">
                {gt("Start the reply to hear it, or read it above.")}
              </p>
            </div>
          ) : null}

          {state.turns.length > 0 ? (
            <div className="flex flex-col gap-3">
              {state.turns.map((turn) => (
                <div key={turn.id} className="flex flex-col gap-2">
                  <div className="ms-auto max-w-[85%] rounded-2xl rounded-br-sm bg-primary px-3.5 py-2 text-sm text-primary-foreground shadow-xs">
                    <p className="whitespace-pre-wrap break-words">{turn.userText}</p>
                  </div>
                  <div className="me-auto max-w-[85%] rounded-2xl rounded-bl-sm bg-muted/80 px-3.5 py-2 text-sm text-foreground">
                    <p className="whitespace-pre-wrap break-words">{turn.replyText}</p>
                  </div>
                </div>
              ))}
            </div>
          ) : (
            <p className="m-auto max-w-sm py-6 text-center text-sm text-muted-foreground">
              {emptyHint(state.phase, botName, gt)}
            </p>
          )}

          {listening ? (
            <div className="flex flex-col gap-2 rounded-2xl border border-border/60 bg-muted/30 p-3">
              <div className="flex items-center justify-between gap-2 text-xs text-muted-foreground">
                <span>{state.speaking ? gt("Hearing you…") : gt("Speak now")}</span>
                <span>{gt("Up to 60 seconds")}</span>
              </div>
              <div aria-hidden className="h-1.5 w-full overflow-hidden rounded-full bg-muted">
                <div
                  className="h-full w-full origin-left rounded-full bg-primary transition-transform duration-75"
                  style={{ transform: `scaleX(${Math.max(0.02, Math.min(1, state.level))})` }}
                />
              </div>
              <meter
                aria-label={gt("Microphone input level")}
                min={0}
                max={1}
                value={state.level}
                className="sr-only"
              />
              <p className="text-xs text-muted-foreground">
                {gt("Pause when you finish to send automatically, or end the turn yourself.")}
              </p>
            </div>
          ) : null}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border/60 bg-background/40 px-5 py-4 sm:px-6">
          <div className="flex flex-wrap items-center gap-2">
            {listening ? (
              <Button size="sm" onClick={onEndTurn}>
                <SquareIcon />
                {gt("End turn")}
              </Button>
            ) : null}
            {readyToRetry || (state.phase === "ready" && statusReady) ? (
              <Button size="sm" onClick={onSpeakAgain}>
                <MicIcon />
                {error?.source === "microphone" && readyToRetry
                  ? gt("Try microphone again")
                  : gt("Speak again")}
              </Button>
            ) : null}
            {state.phase === "unavailable" && !unavailableStatus ? (
              <Button size="sm" onClick={onRefreshStatus}>
                <RotateCcwIcon />
                {gt("Check again")}
              </Button>
            ) : null}
            {playing && state.autoplayBlocked ? (
              <Button size="sm" onClick={onResumePlayback}>
                <PlayIcon />
                {gt("Play reply")}
              </Button>
            ) : null}
            {playing ? (
              <Button size="sm" variant="outline" onClick={onStopPlayback}>
                <SquareIcon />
                {gt("Stop playback")}
              </Button>
            ) : null}
            {busyTurn && !playing ? (
              <p className="text-xs text-muted-foreground">
                {state.phase === "thinking"
                  ? gt("Waiting for the bot's reply. Hang up to stop waiting.")
                  : gt("Sending your recording. Hang up to stop.")}
              </p>
            ) : null}
          </div>
          <Button size="sm" variant="destructive-outline" onClick={onClose}>
            <PhoneOffIcon />
            {gt("Hang up")}
          </Button>
        </div>
      </div>
    </div>
  );
}

/**
 * Full-screen voice call with a bot. Mounted only while open; unmounting disposes the
 * controller, releasing the microphone, timers and reply playback.
 */
export function VoiceCallOverlay({
  environmentId,
  bot,
  onClose,
  onOpenSettings,
}: {
  readonly environmentId: EnvironmentId;
  readonly bot: Bot;
  readonly onClose: () => void;
  readonly onOpenSettings: () => void;
}) {
  const controller = useMemo(
    () =>
      new VoiceCallController({
        agentId: bot.agent.id,
        callStatus: (input) => readTasksWebClient(environmentId).bots.callStatus(input),
        callTurn: (input) => readTasksWebClient(environmentId).bots.callTurn(input),
        startCapture: (callbacks) => startVoiceCallCapture(callbacks),
        createPlayback: (result) => createAudioPlayback(result),
      }),
    [environmentId, bot.agent.id],
  );
  const state = useSyncExternalStore(
    controller.subscribe,
    controller.getState,
    controller.getState,
  );

  // oxlint-disable-next-line t3code/no-unreasoned-state-sync -- starts and disposes the call controller, which owns browser audio and timers while mounted
  useEffect(() => {
    controller.start();
    return () => controller.dispose();
  }, [controller]);

  const hangUp = () => {
    controller.dispose();
    onClose();
  };
  const openSettings = () => {
    controller.dispose();
    onOpenSettings();
  };

  // oxlint-disable-next-line t3code/no-unreasoned-state-sync -- keeps the window Escape listener in step with the open call
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      const current = controller.getState().phase;
      if (current === "processing" || current === "thinking" || current === "playing") return;
      event.preventDefault();
      controller.dispose();
      onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [controller, onClose]);

  if (typeof document === "undefined") return null;
  return createPortal(
    <CallBody
      state={state}
      bot={bot}
      onOpenSettings={openSettings}
      onClose={hangUp}
      onEndTurn={() => controller.endTurn()}
      onSpeakAgain={() => controller.speakAgain()}
      onStopPlayback={() => controller.stopPlayback()}
      onResumePlayback={() => controller.resumePlayback()}
      onRefreshStatus={() => controller.refreshStatus()}
    />,
    document.body,
  );
}
