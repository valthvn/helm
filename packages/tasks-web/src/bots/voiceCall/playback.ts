import { base64ToBytes } from "./audio.ts";
import type { CallAudioPlayback } from "./callController.ts";

/**
 * Plays the reply audio returned by `callTurn`. The Blob owns the decoded audio and its
 * object URL is revoked on dispose, so hanging up mid-reply releases it.
 */
export function createAudioPlayback(result: {
  readonly audioBase64: string;
  readonly audioMimeType: "audio/wav" | "audio/mpeg";
}): CallAudioPlayback {
  const bytes = base64ToBytes(result.audioBase64);
  const buffer = new ArrayBuffer(bytes.byteLength);
  new Uint8Array(buffer).set(bytes);
  const blob = new Blob([buffer], { type: result.audioMimeType });
  const url = URL.createObjectURL(blob);
  const element = new Audio(url);
  element.preload = "auto";
  let pendingSettle: (() => void) | null = null;
  let disposed = false;

  const release = () => {
    const settle = pendingSettle;
    pendingSettle = null;
    settle?.();
  };

  return {
    play() {
      if (disposed) return Promise.reject(new Error("Playback was disposed."));
      return new Promise<void>((resolve, reject) => {
        let settled = false;
        const cleanup = () => {
          element.removeEventListener("ended", onEnded);
          element.removeEventListener("error", onError);
          if (pendingSettle === settle) pendingSettle = null;
        };
        const settle = () => {
          if (settled) return;
          settled = true;
          cleanup();
          resolve();
        };
        const onEnded = () => settle();
        const onError = () => {
          if (settled) return;
          settled = true;
          cleanup();
          reject(new Error("The reply audio could not be played."));
        };
        element.addEventListener("ended", onEnded, { once: true });
        element.addEventListener("error", onError, { once: true });
        pendingSettle = settle;
        element.play().catch((error: unknown) => {
          if (settled) return;
          settled = true;
          cleanup();
          reject(error);
        });
      });
    },
    stop() {
      element.pause();
      element.currentTime = 0;
      release();
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      element.pause();
      element.removeAttribute("src");
      element.load();
      release();
      URL.revokeObjectURL(url);
    },
  };
}
