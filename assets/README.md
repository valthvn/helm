# Helm brand icons

The Helm icon SVGs are the single artwork source for every application icon:

- `helm/helm-icon.svg`: production, night blue and amber
- `helm/helm-blueprint-icon.svg`: development and preview, blueprint blue

Both files use the same ship-wheel and H monogram geometry in a 1024 viewBox.

Run `vp run icons:export` from the repository root to regenerate the tracked desktop, mobile and
web assets from those SVGs. The script writes:

- `assets/prod/helm-*`: production iOS, macOS, Linux universal, Windows ICO and web icons
- `assets/dev/helm-blueprint-*`: development and preview icons, also used for nightly web assets

The development web icons are also copied to `apps/web/public` as the browser favicon, web app
manifest icons and splash screen. Run `vp run icons:check` to verify that the generated assets and
public copies match their sources without changing files. Do not edit the generated PNG or ICO
files directly.

Up.computer's old `assets/prod/upcomputer-*`, `assets/dev/upcomputer-*` and upstream's Icon Composer
projects (`dev/app-icon.icon`, `nightly/app-icon.icon`, `prod/app-icon.icon`) remain in the tree so
their files keep merging cleanly. They are no longer the source of Helm's icons.

## Android launcher and splash artwork

Android masks the central 72dp of a 108dp adaptive canvas, and the Android 12+ splash screen masks
the central two thirds of a 288dp canvas, so the rounded-square desktop icons cannot be used
directly: their silhouette gets framed again and the mark is cropped. Android artwork is instead
rendered from the same Helm SVG sources by upstream's `node scripts/export-android-icons.ts`
into `apps/mobile/assets/helm/`:

- `android-icon-foreground.png` and `android-icon-monochrome.png`: the shared transparent mark,
  sized to stay inside the safe zone for the adaptive foreground and Android's monochrome themed
  icon
- `android-notification-icon.png`: the monochrome notification mark
- `android-icon-background-dev.png`, `android-icon-background-preview.png` and
  `android-icon-background.png`: full-bleed variant backgrounds
- `android-splash-icon-dev.png`, `android-splash-icon-preview.png` and `android-splash-icon.png`:
  the mark composed onto each variant background for the 288dp splash mask

Rerun the export after changing either Helm SVG source when working on the retained mobile app.
Helm has no root task for Android icon export until mobile ships.
