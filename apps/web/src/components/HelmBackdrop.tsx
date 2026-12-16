import { useEffect, useRef } from "react";

import { useClientSettings } from "../hooks/useSettings";
import { HELM_CHART_BACKDROP_ID, resolveHelmBackdrop } from "../helmBackdrops";

function HelmChartBackdrop() {
  return (
    <div
      aria-hidden="true"
      className="helm-backdrop pointer-events-none fixed inset-0 z-0 overflow-hidden select-none"
      data-helm-backdrop=""
      data-helm-backdrop-id="chart"
      data-helm-backdrop-kind="chart"
    >
      <svg
        aria-hidden="true"
        className="h-full w-full"
        focusable="false"
        preserveAspectRatio="xMidYMid slice"
        viewBox="0 0 1600 1000"
      >
        <defs>
          <linearGradient id="helm-backdrop-sky" x1="0" x2="0.85" y1="0" y2="1">
            <stop offset="0" stopColor="var(--helm-backdrop-top)" />
            <stop offset="0.52" stopColor="var(--helm-backdrop-mid)" />
            <stop offset="1" stopColor="var(--helm-backdrop-bottom)" />
          </linearGradient>
          <radialGradient id="helm-backdrop-halo" cx="0.72" cy="0.2" r="0.7">
            <stop offset="0" stopColor="var(--helm-backdrop-halo)" stopOpacity="0.85" />
            <stop offset="0.45" stopColor="var(--helm-backdrop-halo-soft)" stopOpacity="0.45" />
            <stop offset="1" stopColor="var(--helm-backdrop-halo-soft)" stopOpacity="0" />
          </radialGradient>
          <radialGradient id="helm-backdrop-lamp" cx="0.5" cy="0.5" r="0.5">
            <stop offset="0" stopColor="var(--helm-backdrop-beam)" stopOpacity="0.55" />
            <stop offset="0.35" stopColor="var(--helm-backdrop-glow)" stopOpacity="0.22" />
            <stop offset="1" stopColor="var(--helm-backdrop-glow)" stopOpacity="0" />
          </radialGradient>
          <linearGradient id="helm-backdrop-arc" x1="0" x2="1" y1="1" y2="0">
            <stop offset="0" stopColor="var(--helm-backdrop-copper)" stopOpacity="0.18" />
            <stop offset="0.55" stopColor="var(--helm-backdrop-copper)" stopOpacity="0.58" />
            <stop offset="1" stopColor="var(--helm-backdrop-coral)" stopOpacity="0.48" />
          </linearGradient>
          <linearGradient id="helm-backdrop-beam-gradient" x1="1" x2="0.25" y1="0.05" y2="0.85">
            <stop offset="0" stopColor="var(--helm-backdrop-beam)" stopOpacity="0.26" />
            <stop offset="0.55" stopColor="var(--helm-backdrop-glow)" stopOpacity="0.09" />
            <stop offset="1" stopColor="var(--helm-backdrop-glow)" stopOpacity="0" />
          </linearGradient>
          <radialGradient id="helm-backdrop-vignette" cx="0.5" cy="0.45" r="0.75">
            <stop offset="0.45" stopColor="var(--helm-backdrop-vignette)" stopOpacity="0" />
            <stop offset="1" stopColor="var(--helm-backdrop-vignette)" stopOpacity="0.55" />
          </radialGradient>
          <pattern
            id="helm-backdrop-grid-minor"
            width="48"
            height="48"
            patternUnits="userSpaceOnUse"
          >
            <path
              d="M 48 0 H 0 V 48"
              fill="none"
              stroke="var(--helm-backdrop-grid)"
              strokeOpacity="var(--helm-backdrop-grid-opacity)"
              strokeWidth="0.6"
            />
          </pattern>
          <pattern
            id="helm-backdrop-grid-major"
            width="192"
            height="192"
            patternUnits="userSpaceOnUse"
          >
            <path
              d="M 192 0 H 0 V 192"
              fill="none"
              stroke="var(--helm-backdrop-grid)"
              strokeOpacity="var(--helm-backdrop-grid-opacity)"
              strokeWidth="1"
            />
          </pattern>
          <filter id="helm-backdrop-grain" x="0" y="0" width="100%" height="100%">
            <feTurbulence
              baseFrequency="0.82"
              numOctaves="2"
              seed="11"
              stitchTiles="stitch"
              type="fractalNoise"
            />
            <feColorMatrix type="saturate" values="0" />
          </filter>
        </defs>

        <rect width="1600" height="1000" fill="url(#helm-backdrop-sky)" />
        <rect width="1600" height="1000" fill="url(#helm-backdrop-halo)" />
        <rect width="1600" height="1000" fill="url(#helm-backdrop-grid-minor)" />
        <rect width="1600" height="1000" fill="url(#helm-backdrop-grid-major)" />

        <g>
          <polygon fill="url(#helm-backdrop-beam-gradient)" points="1404,124 0,420 0,760" />
          <polygon
            fill="url(#helm-backdrop-beam-gradient)"
            opacity="0.55"
            points="1404,124 1600,420 1600,650"
          />
          <circle cx="1404" cy="124" fill="url(#helm-backdrop-lamp)" r="320" />
          <circle cx="1404" cy="124" fill="url(#helm-backdrop-lamp)" r="110" />
          <g
            fill="none"
            stroke="var(--helm-backdrop-copper)"
            strokeOpacity="0.42"
            strokeWidth="1.2"
          >
            <path d="M 1396 124 L 1398 198 L 1410 198 L 1412 124 Z" />
            <path d="M 1390 198 H 1418" />
            <path d="M 1394 112 H 1414 L 1404 96 Z" />
          </g>
        </g>

        <g
          fill="none"
          stroke="var(--helm-backdrop-line)"
          strokeOpacity="var(--helm-backdrop-line-opacity)"
          strokeWidth="1"
        >
          <path d="M 120 -40 C 20 300 70 690 360 1040" />
          <path d="M 430 -40 C 300 300 350 730 650 1040" />
          <path d="M 760 -40 C 620 330 680 730 990 1040" />
          <path d="M 1110 -40 C 980 320 1040 720 1340 1040" />
          <path d="M 1460 -40 C 1350 300 1410 720 1700 1040" />
          <path d="M -60 260 C 340 160 790 210 1660 60" />
          <path d="M -60 560 C 370 450 870 500 1660 340" />
          <path d="M -60 850 C 420 740 960 800 1660 620" />
        </g>

        <g
          fill="none"
          stroke="var(--helm-backdrop-line)"
          strokeOpacity="var(--helm-backdrop-line-opacity)"
          transform="translate(1160 360)"
        >
          <circle r="86" strokeWidth="1.2" />
          <circle r="146" strokeDasharray="3 9" strokeWidth="1" />
          <circle r="206" strokeWidth="0.8" />
          <circle r="286" strokeWidth="0.8" />
          <circle r="376" strokeDasharray="2 12" strokeWidth="1" />
          <circle r="478" strokeWidth="0.7" />
          <circle r="590" strokeWidth="0.7" />
          <path d="M -590 0 H 590 M 0 -590 V 590" />
          <path d="M -417 -417 L 417 417 M 417 -417 L -417 417" />
          <circle r="18" stroke="var(--helm-backdrop-line-strong)" strokeWidth="1" />
          <path
            d="M 0 -20 L 9 0 L 0 20 L -9 0 Z"
            stroke="var(--helm-backdrop-line-strong)"
            strokeWidth="1"
          />
        </g>

        <g fill="none" stroke="var(--helm-backdrop-line-strong)" strokeOpacity="0.45">
          <circle cx="1160" cy="360" r="4" fill="var(--helm-backdrop-glow)" stroke="none" />
          <path d="M 232 196 L 232 244 M 208 220 H 256" strokeWidth="1" />
          <circle cx="232" cy="220" r="27" strokeWidth="0.8" strokeOpacity="0.55" />
        </g>

        <g fill="none" stroke="var(--helm-backdrop-line)" strokeOpacity="0.13" strokeWidth="1">
          <path d="M -40 792 C 150 730 292 788 272 884 S 120 1000 -40 978 Z" />
          <path d="M 20 822 C 145 780 245 818 232 878 S 120 962 12 944 Z" />
          <path d="M 640 1040 C 700 900 860 850 980 920 S 1160 1040 1160 1040" />
          <path d="M 700 1040 C 748 934 858 898 944 952 S 1072 1040 1072 1040" />
        </g>

        <g fill="none" strokeLinecap="round">
          <path
            d="M -90 946 C 330 720 900 764 1688 176"
            stroke="url(#helm-backdrop-arc)"
            strokeOpacity="0.22"
            strokeWidth="9"
          />
          <path
            d="M -90 946 C 330 720 900 764 1688 176"
            stroke="url(#helm-backdrop-arc)"
            strokeWidth="2"
          />
          <path
            d="M -120 760 A 980 980 0 0 1 1620 120"
            stroke="var(--helm-backdrop-copper)"
            strokeOpacity="0.3"
            strokeWidth="1.2"
          />
          <path
            d="M -80 610 A 1080 1080 0 0 1 1610 30"
            stroke="var(--helm-backdrop-coral)"
            strokeOpacity="0.18"
            strokeWidth="1"
            strokeDasharray="4 14"
          />
        </g>

        <rect
          width="1600"
          height="1000"
          className="mix-blend-overlay"
          filter="url(#helm-backdrop-grain)"
          opacity="var(--helm-backdrop-grain-opacity)"
        />
        <rect width="1600" height="1000" fill="url(#helm-backdrop-vignette)" />
      </svg>
    </div>
  );
}

function AnimatedHelmBackdrop({
  id,
  videoUrl,
  webmUrl,
  posterUrl,
}: {
  readonly id: string;
  readonly videoUrl: string;
  readonly webmUrl?: string | undefined;
  readonly posterUrl: string;
}) {
  const videoRef = useRef<HTMLVideoElement>(null);

  // Keeps the video's playback in step with reduced-motion and document visibility.
  // oxlint-disable-next-line t3code/no-unreasoned-state-sync -- syncs an external media element with OS motion preference and tab visibility.
  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    const sync = () => {
      if (media.matches || document.visibilityState !== "visible") {
        video.pause();
        return;
      }
      void video.play().catch(() => undefined);
    };
    sync();
    media.addEventListener("change", sync);
    document.addEventListener("visibilitychange", sync);
    return () => {
      media.removeEventListener("change", sync);
      document.removeEventListener("visibilitychange", sync);
    };
  }, []);

  return (
    <div
      aria-hidden="true"
      className="helm-backdrop pointer-events-none fixed inset-0 z-0 overflow-hidden select-none"
      data-helm-backdrop=""
      data-helm-backdrop-id={id}
      data-helm-backdrop-kind="video"
    >
      <img
        alt=""
        className="h-full w-full object-cover"
        decoding="async"
        draggable={false}
        src={posterUrl}
      />
      <video
        ref={videoRef}
        autoPlay
        className="absolute inset-0 h-full w-full object-cover"
        loop
        muted
        playsInline
        poster={posterUrl}
        preload="auto"
      >
        {webmUrl ? <source src={webmUrl} type="video/webm" /> : null}
        <source src={videoUrl} type="video/mp4" />
      </video>
    </div>
  );
}

export function HelmBackdrop({ backdropId }: { readonly backdropId?: string } = {}) {
  const storedBackdrop = useClientSettings((settings) => settings.helmBackdrop);
  const resolved = resolveHelmBackdrop(backdropId ?? storedBackdrop);
  if (resolved.kind === "chart" && resolved.id === HELM_CHART_BACKDROP_ID) {
    return <HelmChartBackdrop />;
  }
  if (resolved.kind === "video" && resolved.videoUrl && resolved.posterUrl) {
    return (
      <AnimatedHelmBackdrop
        id={resolved.id}
        posterUrl={resolved.posterUrl}
        videoUrl={resolved.videoUrl}
        webmUrl={resolved.webmUrl}
      />
    );
  }
  return (
    <div
      aria-hidden="true"
      className="helm-backdrop pointer-events-none fixed inset-0 z-0 overflow-hidden select-none"
      data-helm-backdrop=""
      data-helm-backdrop-id={resolved.id}
      data-helm-backdrop-kind="image"
    >
      <img
        alt=""
        className="h-full w-full object-cover"
        decoding="async"
        draggable={false}
        src={resolved.imageUrl}
      />
    </div>
  );
}
