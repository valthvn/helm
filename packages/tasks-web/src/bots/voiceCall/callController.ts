import type {
  BotCallTurnResult,
  BotVoiceCallStatus,
  TaskAgentId,
} from "@t3tools/tasks-contracts/v1";
import type { VoiceCallCaptureResult, VoiceCallCaptureSession } from "./capture.ts";
import { classifyMicrophoneError } from "./audio.ts";

export type CallPhase =
  | "connecting"
  | "unavailable"
  | "listening"
  | "processing"
  | "thinking"
  | "playing"
  | "ready";

export interface CallTurnEntry {
  readonly id: number;
  readonly userText: string;
  readonly replyText: string;
}

export interface CallErrorState {
  readonly code: string;
  readonly detail: string | null;
  readonly source: "status" | "turn" | "microphone";
}

export interface VoiceCallState {
  readonly phase: CallPhase;
  readonly status: BotVoiceCallStatus | null;
  readonly statusError: CallErrorState | null;
  readonly error: CallErrorState | null;
  readonly turns: ReadonlyArray<CallTurnEntry>;
  readonly level: number;
  readonly speaking: boolean;
  readonly autoplayBlocked: boolean;
}

export interface CallAudioPlayback {
  /** Resolves when playback reaches its end (or is stopped), rejects on autoplay refusal or error. */
  play(): Promise<void>;
  stop(): void;
  dispose(): void;
}

export interface VoiceCallControllerDependencies {
  readonly agentId: TaskAgentId;
  readonly callStatus: (input: { readonly agentId: TaskAgentId }) => Promise<BotVoiceCallStatus>;
  readonly callTurn: (input: {
    readonly agentId: TaskAgentId;
    readonly audioBase64: string;
    readonly audioMimeType: "audio/pcm";
  }) => Promise<BotCallTurnResult>;
  readonly startCapture: (callbacks: {
    readonly onLevel?: (level: number) => void;
    readonly onSpeechChange?: (speaking: boolean) => void;
    readonly onComplete: (result: VoiceCallCaptureResult) => void;
    readonly onError: (error: unknown) => void;
  }) => VoiceCallCaptureSession;
  readonly createPlayback: (result: {
    readonly audioBase64: string;
    readonly audioMimeType: "audio/wav" | "audio/mpeg";
  }) => CallAudioPlayback;
  readonly thinkingDelayMs?: number;
}

const DEFAULT_THINKING_DELAY_MS = 800;

const INITIAL_STATE: VoiceCallState = {
  phase: "connecting",
  status: null,
  statusError: null,
  error: null,
  turns: [],
  level: 0,
  speaking: false,
  autoplayBlocked: false,
};

function readError(error: unknown): { code?: string; message?: string } {
  if (typeof error === "object" && error !== null) {
    const record = error as { code?: unknown; message?: unknown; cause?: unknown };
    const code = typeof record.code === "string" ? record.code : undefined;
    const message = typeof record.message === "string" ? record.message : undefined;
    if (code !== undefined || message !== undefined) {
      return {
        ...(code !== undefined ? { code } : {}),
        ...(message !== undefined ? { message } : {}),
      };
    }
    if (record.cause !== undefined) return readError(record.cause);
  }
  if (typeof error === "string") return { message: error };
  return {};
}

function isAutoplayRefusal(error: unknown): boolean {
  const name =
    typeof error === "object" && error !== null && "name" in error && typeof error.name === "string"
      ? error.name
      : "";
  return name === "NotAllowedError";
}

const MICROPHONE_ERROR_CODES: Record<ReturnType<typeof classifyMicrophoneError>, string> = {
  unsupported: "microphone_unsupported",
  permission: "microphone_permission",
  "not-found": "microphone_not_found",
  busy: "microphone_busy",
  disconnected: "microphone_disconnected",
  processing: "microphone_processing",
  unknown: "microphone_unavailable",
};

/**
 * The voice call's turn loop, independent of React and the browser: checks call status,
 * records a turn, sends it to `callTurn`, plays the reply, and listens again. `dispose()`
 * releases the microphone/playback and ignores any late RPC result so hanging up never
 * writes into a closed call.
 */
export class VoiceCallController {
  private state: VoiceCallState = INITIAL_STATE;
  private readonly listeners = new Set<() => void>();
  private readonly deps: VoiceCallControllerDependencies;
  private capture: VoiceCallCaptureSession | null = null;
  private captureToken: object | null = null;
  private playback: CallAudioPlayback | null = null;
  private thinkingTimer: ReturnType<typeof setTimeout> | undefined;
  private generation = 0;
  private destroyed = false;
  private turnInFlight = false;
  private turnEntryId = 0;

  constructor(deps: VoiceCallControllerDependencies) {
    this.deps = deps;
  }

  getState = (): VoiceCallState => this.state;

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  /** Checks STT/TTS readiness and starts listening when both are ready. */
  readonly start = (): void => {
    this.destroyed = false;
    const generation = ++this.generation;
    this.clearThinkingTimer();
    this.cancelCapture();
    this.disposePlayback();
    this.turnInFlight = false;
    this.update({
      phase: "connecting",
      statusError: null,
      error: null,
      level: 0,
      speaking: false,
      autoplayBlocked: false,
    });
    void this.deps.callStatus({ agentId: this.deps.agentId }).then(
      (status) => {
        if (!this.isCurrent(generation)) return;
        if (!this.statusReady(status)) {
          this.update({ phase: "unavailable", status });
          return;
        }
        this.update({ status });
        this.beginListening();
      },
      (error: unknown) => {
        if (!this.isCurrent(generation)) return;
        this.update({
          phase: "unavailable",
          statusError: this.callError(error, "status", "status_failed"),
        });
      },
    );
  };

  /** Re-checks readiness and resumes the call when possible. */
  readonly refreshStatus = (): void => {
    this.start();
  };

  /** Starts a new listening turn after a reply, error, or manual stop. */
  readonly speakAgain = (): void => {
    if (this.destroyed) return;
    const status = this.state.status;
    if (status === null || !this.statusReady(status)) {
      this.start();
      return;
    }
    if (
      this.state.phase === "listening" ||
      this.state.phase === "processing" ||
      this.state.phase === "thinking" ||
      this.state.phase === "playing"
    )
      return;
    this.beginListening();
  };

  /** Ends the current turn manually and sends what was recorded. */
  readonly endTurn = (): void => {
    if (this.state.phase !== "listening" || this.capture === null) return;
    this.update({ phase: "processing", level: 0, speaking: false });
    this.capture.finish();
  };

  /** Stops playback without listening again; the person can replay by speaking again. */
  readonly stopPlayback = (): void => {
    if (this.state.phase !== "playing" && !this.state.autoplayBlocked) return;
    this.generation += 1;
    this.disposePlayback();
    this.update({ phase: "ready", autoplayBlocked: false });
  };

  /** Retries playback after the browser refused to autoplay the reply. */
  readonly resumePlayback = (): void => {
    const playback = this.playback;
    if (!this.state.autoplayBlocked || playback === null) return;
    const generation = this.generation;
    this.update({ autoplayBlocked: false });
    void this.watchPlayback(playback, generation);
  };

  /** Releases everything and ignores late results. Idempotent. */
  readonly dispose = (): void => {
    if (this.destroyed) return;
    this.destroyed = true;
    this.generation += 1;
    this.turnInFlight = false;
    this.clearThinkingTimer();
    this.cancelCapture();
    this.disposePlayback();
  };

  private statusReady(status: BotVoiceCallStatus): boolean {
    return status.stt.state === "ready" && status.tts.state === "ready";
  }

  private isCurrent(generation: number): boolean {
    return !this.destroyed && generation === this.generation;
  }

  private beginListening(): void {
    const status = this.state.status;
    if (this.destroyed || status === null || !this.statusReady(status)) return;
    const generation = ++this.generation;
    this.clearThinkingTimer();
    this.cancelCapture();
    this.disposePlayback();
    this.turnInFlight = false;
    this.update({
      phase: "listening",
      error: null,
      level: 0,
      speaking: false,
      autoplayBlocked: false,
    });
    const token = {};
    this.captureToken = token;
    let session: VoiceCallCaptureSession;
    try {
      session = this.deps.startCapture({
        onLevel: (level) => {
          if (this.isCurrent(generation)) this.update({ level });
        },
        onSpeechChange: (speaking) => {
          if (this.isCurrent(generation)) this.update({ speaking });
        },
        onComplete: (result) => {
          if (!this.isCurrent(generation) || this.captureToken !== token) return;
          this.captureToken = null;
          this.capture = null;
          this.sendTurn(result, generation);
        },
        onError: (error) => {
          if (!this.isCurrent(generation) || this.captureToken !== token) return;
          this.captureToken = null;
          this.capture = null;
          this.handleMicrophoneError(error);
        },
      });
    } catch (error) {
      this.handleMicrophoneError(error);
      return;
    }
    if (
      this.isCurrent(generation) &&
      this.state.phase === "listening" &&
      this.captureToken === token
    )
      this.capture = session;
    else session.cancel();
  }

  private handleMicrophoneError(error: unknown): void {
    const kind = classifyMicrophoneError(error);
    const message =
      error instanceof Error && error.message.length > 0 && error.message !== kind
        ? error.message
        : null;
    this.update({
      phase: "ready",
      level: 0,
      speaking: false,
      error: {
        code: MICROPHONE_ERROR_CODES[kind],
        detail: message,
        source: "microphone",
      },
    });
  }

  private sendTurn(result: VoiceCallCaptureResult, generation: number): void {
    if (this.turnInFlight) return;
    if (result.audioBase64.length === 0 || result.durationMs <= 0) {
      this.update({
        phase: "ready",
        level: 0,
        speaking: false,
        error: { code: "voice_no_speech", detail: null, source: "turn" },
      });
      return;
    }
    this.turnInFlight = true;
    this.update({ phase: "processing", level: 0, speaking: false, error: null });
    const thinkingDelayMs = this.deps.thinkingDelayMs ?? DEFAULT_THINKING_DELAY_MS;
    this.clearThinkingTimer();
    this.thinkingTimer = setTimeout(() => {
      this.thinkingTimer = undefined;
      if (this.isCurrent(generation) && this.state.phase === "processing")
        this.update({ phase: "thinking" });
    }, thinkingDelayMs);
    void this.deps
      .callTurn({
        agentId: this.deps.agentId,
        audioBase64: result.audioBase64,
        audioMimeType: "audio/pcm",
      })
      .then(
        (reply) => {
          if (!this.isCurrent(generation)) return;
          this.clearThinkingTimer();
          this.turnInFlight = false;
          this.update({
            turns: [
              ...this.state.turns,
              {
                id: ++this.turnEntryId,
                userText: reply.userText,
                replyText: reply.replyText,
              },
            ],
            phase: "playing",
            error: null,
            autoplayBlocked: false,
          });
          this.startPlayback(reply, generation);
        },
        (error: unknown) => {
          if (!this.isCurrent(generation)) return;
          this.clearThinkingTimer();
          this.turnInFlight = false;
          this.update({
            phase: "ready",
            level: 0,
            speaking: false,
            error: this.callError(error, "turn", "voice_unavailable"),
          });
        },
      );
  }

  private startPlayback(reply: BotCallTurnResult, generation: number): void {
    let playback: CallAudioPlayback;
    try {
      playback = this.deps.createPlayback({
        audioBase64: reply.audioBase64,
        audioMimeType: reply.audioMimeType,
      });
    } catch (error) {
      const { message } = readError(error);
      this.update({
        phase: "ready",
        error: { code: "playback_failed", detail: message ?? null, source: "turn" },
      });
      return;
    }
    this.playback = playback;
    void this.watchPlayback(playback, generation);
  }

  private async watchPlayback(playback: CallAudioPlayback, generation: number): Promise<void> {
    try {
      await playback.play();
    } catch (error) {
      if (!this.isCurrent(generation) || this.playback !== playback) return;
      if (isAutoplayRefusal(error)) {
        this.update({ autoplayBlocked: true });
        return;
      }
      const { message } = readError(error);
      this.disposePlayback();
      this.update({
        phase: "ready",
        autoplayBlocked: false,
        error: { code: "playback_failed", detail: message ?? null, source: "turn" },
      });
      return;
    }
    if (!this.isCurrent(generation) || this.playback !== playback) return;
    this.disposePlayback();
    this.beginListening();
  }

  private callError(error: unknown, source: "status" | "turn", fallback: string): CallErrorState {
    const { code, message } = readError(error);
    return { code: code ?? fallback, detail: message ?? null, source };
  }

  private update(patch: Partial<VoiceCallState>): void {
    this.state = { ...this.state, ...patch };
    for (const listener of this.listeners) listener();
  }

  private clearThinkingTimer(): void {
    if (this.thinkingTimer !== undefined) clearTimeout(this.thinkingTimer);
    this.thinkingTimer = undefined;
  }

  private cancelCapture(): void {
    const capture = this.capture;
    this.capture = null;
    this.captureToken = null;
    capture?.cancel();
  }

  private disposePlayback(): void {
    const playback = this.playback;
    this.playback = null;
    playback?.dispose();
  }
}
