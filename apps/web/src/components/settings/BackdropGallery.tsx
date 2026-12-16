import { DEFAULT_UNIFIED_SETTINGS } from "@t3tools/contracts/settings";
import { useGT, useMessages } from "gt-react";
import { useRef } from "react";

import {
  HELM_ANIMATED_PRESETS,
  HELM_BACKDROP_SOURCES,
  HELM_BACKDROP_STYLES,
  helmAnimatedBackdropId,
  helmStaticBackdropId,
  resolveHelmBackdrop,
  type HelmBackdropSourceId,
} from "../../helmBackdrops";
import { cn } from "../../lib/utils";
import { useSearchableSetting } from "./settingsSearch";
import { SettingResetButton } from "./settingsLayout";
import { useScopedSettings, useUpdateScopedSettings } from "./useScopedSettings";

function AnimatedTilePreview({
  videoUrl,
  posterUrl,
}: {
  readonly videoUrl: string;
  readonly posterUrl: string;
}) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const play = () => {
    void videoRef.current?.play().catch(() => undefined);
  };
  const stop = () => {
    const video = videoRef.current;
    if (!video) return;
    video.pause();
    video.currentTime = 0;
  };
  return (
    <>
      <img
        alt=""
        className="h-full w-full object-cover"
        decoding="async"
        draggable={false}
        loading="lazy"
        src={posterUrl}
      />
      <video
        ref={videoRef}
        className="absolute inset-0 h-full w-full object-cover opacity-0 transition-opacity duration-200 group-hover:opacity-100 group-focus-visible:opacity-100"
        loop
        muted
        onBlur={stop}
        onFocus={play}
        onPointerEnter={play}
        onPointerLeave={stop}
        playsInline
        poster={posterUrl}
        preload="none"
      >
        <source src={videoUrl} type="video/mp4" />
      </video>
    </>
  );
}

function BackdropTile({
  id,
  label,
  selected,
  onSelect,
}: {
  readonly id: string;
  readonly label: string;
  readonly selected: boolean;
  readonly onSelect: (id: string) => void;
}) {
  const gt = useGT();
  const resolved = resolveHelmBackdrop(id);
  return (
    <button
      aria-label={label}
      aria-pressed={selected}
      className={cn(
        "group relative aspect-video w-full overflow-hidden rounded-xl border text-left outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset",
        selected
          ? "border-primary ring-2 ring-primary/70"
          : "border-border/60 hover:border-foreground/30",
      )}
      onClick={() => onSelect(id)}
      type="button"
    >
      {resolved.kind === "video" && resolved.videoUrl && resolved.posterUrl ? (
        <AnimatedTilePreview posterUrl={resolved.posterUrl} videoUrl={resolved.videoUrl} />
      ) : resolved.imageUrl ? (
        <img
          alt=""
          className="h-full w-full object-cover"
          decoding="async"
          draggable={false}
          loading="lazy"
          src={resolved.imageUrl}
        />
      ) : null}
      <span className="pointer-events-none absolute inset-x-0 bottom-0 flex items-center justify-between gap-1 bg-gradient-to-t from-black/85 via-black/35 to-transparent px-2 pb-1.5 pt-4 text-2xs font-medium leading-tight text-white">
        <span className="truncate">{label}</span>
        {resolved.kind === "video" ? (
          <span className="shrink-0 rounded-full bg-white/15 px-1.5 py-0.5 text-3xs uppercase tracking-wide text-white/90 backdrop-blur">
            {gt("Animated")}
          </span>
        ) : null}
      </span>
    </button>
  );
}

function BackdropSourceGroup({
  sourceId,
  label,
  selectedId,
  onSelect,
}: {
  readonly sourceId: HelmBackdropSourceId;
  readonly label: string;
  readonly selectedId: string;
  readonly onSelect: (id: string) => void;
}) {
  const gt = useGT();
  const m = useMessages();
  return (
    <div className="space-y-2.5">
      <h3 className="px-1 text-xs font-semibold uppercase tracking-widest text-muted-foreground">
        {label}
      </h3>
      <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3 xl:grid-cols-4">
        {HELM_BACKDROP_STYLES.map((style) => {
          const id = helmStaticBackdropId(sourceId, style.id);
          return (
            <BackdropTile
              id={id}
              key={id}
              label={m(style.label)}
              onSelect={onSelect}
              selected={selectedId === id}
            />
          );
        })}
        {HELM_ANIMATED_PRESETS.map((preset) => {
          const id = helmAnimatedBackdropId(sourceId, preset.id);
          return (
            <BackdropTile
              id={id}
              key={id}
              label={gt("{preset} (animated)", { preset: m(preset.label) })}
              onSelect={onSelect}
              selected={selectedId === id}
            />
          );
        })}
      </div>
    </div>
  );
}

export function BackdropGallery() {
  const gt = useGT();
  const m = useMessages();
  const searchableSetting = useSearchableSetting();
  const settings = useScopedSettings();
  const updateSettings = useUpdateScopedSettings();

  return (
    <div className="space-y-5 p-3 sm:p-4" id={searchableSetting("helm-backdrop").id}>
      <div className="flex items-start justify-between gap-3">
        <p className="text-sm text-muted-foreground">
          {gt(
            "Temporary gallery: every Helm backdrop with every free ASCII Magic variant, animated Dither loops included.",
          )}
        </p>
        {settings.helmBackdrop !== DEFAULT_UNIFIED_SETTINGS.helmBackdrop ? (
          <SettingResetButton
            ariaLabel={gt("Reset backdrop to default")}
            onClick={() => updateSettings({ helmBackdrop: DEFAULT_UNIFIED_SETTINGS.helmBackdrop })}
          />
        ) : null}
      </div>
      {HELM_BACKDROP_SOURCES.map((source) => (
        <BackdropSourceGroup
          key={source.id}
          label={m(source.label)}
          onSelect={(helmBackdrop) => updateSettings({ helmBackdrop })}
          selectedId={settings.helmBackdrop}
          sourceId={source.id}
        />
      ))}
    </div>
  );
}
