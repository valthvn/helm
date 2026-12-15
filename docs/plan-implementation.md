# Plan d'implémentation — Helm MVP

À valider avant d'écrire du code. Décisions de référence : [GLOSSARY.md](../GLOSSARY.md), [scope-mvp.md](./scope-mvp.md), ADRs [0001](./adr/0001-fork-up-computer-comme-base.md) à [0004](./adr/0004-appel-vocal-mvp-hybride.md).

## Contraintes de départ

- Fork de `krl-gr/upcomputer` (TypeScript, MIT) dans `/home/valentint/Documents/Helm`, en conservant `katana-analysis/`, `GLOSSARY.md` et `docs/`.
- Outillage amont : Vite+ (`vp`), monorepo `apps/server`, `apps/web`, `apps/desktop`, `apps/mobile`, `packages/*`, `native/*`.
- Le dépôt amont masque ses fonctionnalités via une composition de *product flags* (`packages/shared/src/productFlags.ts`) et applique sa marque via des scripts (`scripts/apply-branding.ts`, `scripts/check-branding.ts`). On réutilise ces deux mécanismes au lieu de supprimer massivement du code.

## Jalons

### M0 — Fork propre et build vert
1. Cloner up.computer dans `Helm/` (sans écraser l'existant), conserver un remote `upstream` vers `krl-gr/upcomputer`.
2. Installer les dépendances (`vp i`) et lancer la suite de référence : typecheck, lint, tests, `vp run dev` (serveur + web).
3. Vérifier que le serveur local démarre, qu'une session de harness (Claude Code ou Codex déjà installé) fonctionne, et que l'app Electron se lance.

**Sortie** : Helm hérité fonctionnel, aucune modification de comportement.

### M1 — Identité Helm + composition de produit
1. Créer une identité Helm (nom, icônes, nom de paquet `helm`, dossier de données `~/.helm`, URL/serveur local, écran d'accueil, licences) en suivant le modèle `scripts/apply-branding.ts` ; remplacer les références Up.computer visibles.
2. Définir `HELM_PRODUCT_FLAGS` (composition propre) pour masquer les éléments ❌/🕓 de [scope-mvp.md](./scope-mvp.md) : planner perso, devices, triage, navigateur par défaut, issues, guest links, références mobile, politique managée, workflows Labs, prompt links, etc.
3. Couper la télémétrie produit par défaut et les endpoints Up.computer Connect/marketing ; garder E1 (accès distant) dans le code mais masqué par flag.
4. Retirer des builds les cibles non livrées (app mobile, site marketing) si elles ne bloquent rien ; sinon les laisser hors composition.
5. `check-branding` et les tests de flags passent.

**Sortie** : app qui s'appelle Helm, périmètre MVP visible, sans casser le reste du code hérité.

### M2 — Harness, bots, tâches
1. Vérifier et configurer les harness first-class : Claude Code, Codex, OpenCode, ACP. Cursor/Antigravity/Kiro/Pi/Muse/fx restent hérités non testés.
2. Basculer Grok Build en optionnel désactivé par défaut (flag/configuration, pas de mise en avant, aucune fonctionnalité qui en dépend).
3. Vérifier le parcours complet : créer un Bot, mémoire, `@mention` depuis un autre chat, délégation à un Worker/Task, Routine planifiée qui crée une Task.
4. S'assurer qu'aucun outil ou texte de prompt ne mentionne la recherche X ou une dépendance xAI/Grok.

**Sortie** : cœur « bots + tâches + workers + routines » validé de bout en bout.

### M3 — UI inspirée de Katana (pas une copie 1:1)
1. Ajouter un thème sombre translucide par défaut, inspiration Katana (verre dépoli, coins arrondis, fond flouté, chrome allégé) via les variables de thème et les primitives existantes (`apps/web/src/index.css`, `components/ui`) — sans retirer d'élément fonctionnel de l'UI.
2. Conserver tous les panneaux et actions du périmètre ; réduire uniquement le poids visuel (séparateurs, densité, transparence), thème clair/sombre toujours disponible.
3. Vérifier lisibilité, contraste, performances de flou et le rendu dans Electron + navigateur.

**Sortie** : Helm a son identité visuelle, parité fonctionnelle intacte.

### M4 — Appel vocal (MVP)
1. **UI** : bouton « Appeler » dans le chat d'un Bot → vue plein écran (avatar/état du bot, transcription en direct, bouton raccrocher). À la fin, transcription écrite ajoutée au Thread du Bot.
2. **Protocole** : rpc/WS audio entre client et serveur, tours de parole avec détection de fin de parole (VAD).
3. **Couche voix serveur** : interface `VoiceEngine` avec STT et TTS ; adaptateur local par défaut (`whisper.cpp` pour STT, Kokoro/Piper pour TTS) avec téléchargement/gestion des modèles binaires ; adaptateurs API tiers optionnels configurables dans les réglages.
4. **Intégration** : le texte transcrit est envoyé au harness du Bot comme un message normal ; la réponse texte du Bot est synthétisée et jouée, puis le tour suivant démarre.
5. Réutiliser la dictée existante (D6) pour la saisie vocale du composer ; ne pas la confondre avec l'appel.
6. Tests : moteur vocal mocké, aller-retour d'un appel dans un Thread, gestion des erreurs (micro refusé, modèle absent, harness occupé).

**Sortie** : appel vocal fonctionnel sans clé API, avec option API.

### M5 — Finitions et validation
1. i18n : FR par défaut, EN second (compléter les chaînes nouvelles : appel vocal, thème, réglages).
2. Nettoyer les écrans/liens hérités encore visibles (à propos, onboarding, réglages) pour refléter Helm et le périmètre.
3. Tests + typecheck + lint ; build web, serveur et Electron ; lancement `helm`/serveur local et smoke test navigateur.
4. Documenter l'installation et les limites connues.

**Sortie** : MVP Helm utilisable au quotidien.

## Hors MVP (gardé visible dans le code ou préparé)

- Cloud/hybride : environnements liés, accès distant (E1).
- Vocal full-duplex interruptible.
- Routines sur événements, groupes de bots/bot primaire, workflows, multi-repo, planner, 1Password, mobile natif.
