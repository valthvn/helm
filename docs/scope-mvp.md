# Périmètre MVP de Helm

Arbitrage validé (✅ garder · 🔧 garder mais simplifier/alléger · 🕓 après le MVP · ❌ couper). Les fonctionnalités coupées ou reportées sont masquées via la composition de *product flags* héritée de up.computer (`packages/shared/src/productFlags.ts`) plutôt que supprimées quand c'est possible.

## Interface & navigation

| ID | Fonctionnalité | Statut |
|---|---|---|
| A1 | Threads : sidebar, épingler, archiver, recherche ; snooze, settle, side-chats reportés | 🔧 |
| A2 | Section Bots dans la sidebar (chat permanent par bot) | ✅ |
| A3 | Panneau Tasks à droite du chat (`K`) | ✅ |
| A4 | Composer : Markdown live, pièces jointes, `@` bots/modèles/threads, `#` PR, `/` skills, file d'attente/steering ; stash/rewind reportés | 🔧 |
| A5 | Palette de commandes, raccourcis clavier, navigation clavier | ✅ |
| A6 | Thème translucide Katana + clair/sombre + LaTeX ; CSS custom/images de fond reportés | 🔧 |
| A7 | Journal d'activité + Zen mode | ✅ |
| A8 | Panneau droit à onglets (diff, fichiers, terminal, tâches, PR) | ✅ |
| A9 | Recherche globale et filtres de threads | ✅ |
| A10 | Onboarding + import des sessions Claude/Codex/Pi | 🔧 |
| A11 | Layout responsive (web) | 🔧 |
| F1 | UI **inspirée de Katana** (translucide, plus simple — pas une copie 1:1), **sans retirer de fonctionnalités** | ✅ |

## Agents & exécution

| ID | Fonctionnalité | Statut |
|---|---|---|
| B1 | Harness first-class testés : Claude Code, Codex, OpenCode, ACP ; Cursor/Antigravity/Kiro/Pi/Muse/fx hérités non testés ; Grok Build optionnel désactivé par défaut | 🔧 |
| B2 | Projets Git + threads scratch | ✅ |
| B3 | Worktrees isolés par thread | ✅ |
| B4 | Projets multi-repos | 🕓 |
| B5 | Modes de permission (Supervised, Auto-accept edits, Auto, Full access, hooks) | ✅ |
| B6 | Changement de provider/modèle en cours de thread + handoffs de contexte | ✅ |
| B7 | Subagents (délégués + natifs provider) | ✅ |
| B8 | Terminal intégré | ✅ |
| B9 | Diffs & fichiers (par tour, non commités, branche, commits, recherche, éditeur, commentaires inline, aperçus) | ✅ |
| B10 | Source control : GitHub d'abord ; GitLab/Gitea/Bitbucket/Azure/Linear/Jira, stacks, watch CI reportés | 🔧 |
| B11 | Usage & limites (tokens, coûts) | 🔧 reporté |
| B12 | Modèles de génération de texte (titres, commits, PR) | 🕓 |

## Bots, tâches & automatisation

| ID | Fonctionnalité | Statut |
|---|---|---|
| C1 | Bots : chat permanent, instructions, modèle/provider, projet ; avatar simple | ✅ |
| C2 | Invocation par `@nom` depuis n'importe quel chat | ✅ |
| C3 | Mémoire éditable (`Remember:`, managed by agent) | ✅ |
| C4 | Travail en arrière-plan : bot → task/worker → retour dans le chat | ✅ |
| C5 | Tasks : titre, description, statut, tags, runs | ✅ |
| C6 | Workers : setup sauvegardé, déclencheurs statut/tags, pause/archive | ✅ |
| C7 | Automations/Routines planifiées (daily/weekly/monthly/cron, fuseau, run manqué) | ✅ |
| C8 | Planner « Me » (tâches perso, jours) | 🕓 |
| C9 | Workflows (Labs) TypeScript multi-étapes | 🕓 |
| C10 | Routines sur événements (GitHub, Slack, e-mail, webhook) | 🕓 |
| C11 | Bot primaire, groupes de bots, DM inter-bots | 🕓 |
| C12 | MCP servers & skills | ✅ |
| C13 | Secrets basiques (stockage local) ; 1Password CLI/Connect reporté | 🔧 |
| C14 | Approbations : cartes, règles Ask first, Auto Review | ✅ |
| C15 | SnapShots | ❌ |
| C16 | Prompt links | 🕓 |
| C17 | Attachement de fichiers/images aux réponses de l'agent | ✅ |
| C18 | Outside agents (MCP / `up thread`) | 🕓 |
| C19 | CLI `up` : sous-ensemble (serveur, doctor, remote) | 🔧 |

## Outils workspace & médias

| ID | Fonctionnalité | Statut |
|---|---|---|
| D1 | **Navigateur intégré complet** (onglets, profils, viewports, inspecteur d'élément, annotations, enregistrements, accès agent) | ✅ |
| D2 | Import de sessions navigateur (cookies) | 🕓 |
| D3 | Navigateur par défaut (macOS) | ❌ |
| D4 | Devices (simulateurs iOS, émulateurs Android, SSH) | ❌ |
| D5 | Réponses visuelles HTML inline + MCP Apps | ✅ |
| D6 | Saisie vocale / dictée dans le composer | ✅ |

## Accès distant, infra & admin

| ID | Fonctionnalité | Statut |
|---|---|---|
| E1 | Accès distant / environnements liés — requis pour le volet cloud/hybride de Q6 | 🕓 |
| E2 | Guest links | ❌ |
| E3 | Apps mobiles natives + notifications push | ❌ |
| E4 | Service en arrière-plan (daemon, `service.env`, OOM, `up doctor`) | ✅ |
| E5 | Mises à jour (desktop/serveur/providers) | 🔧 |
| E6 | Diagnostics, traces, logs de crash | 🔧 basique |
| E7 | Télémétrie / analytics / OTLP | ❌ (opt-in seulement) |
| E8 | Politique managée entreprise | ❌ |
| E9 | i18n — **FR par défaut**, EN second | 🔧 |
| E10 | Page licences open source | ✅ |
| E11 | Triage d'issue | ❌ |
| E12 | Site marketing / packages mobile | ❌ |

## Spécifique Helm

| ID | Fonctionnalité | Statut |
|---|---|---|
| F1 | UI translucide « Katana » | ✅ |
| F2 | Appel vocal (hybride local-first, tours de parole, transcription dans le thread) | ✅ MVP |
| F3 | Recherche X | ❌ (aucune dépendance Grok/xAI) |
| F4 | Option cloud/hybride | 🕓 |

## Décisions hors tableau

- Licence MIT ; fork de up.computer.
- Web-first (serveur local + navigateur/PWA) **et** app desktop Electron conservée dès le MVP.
- Exécution par harness uniquement ; pas de fournisseur API de modèle direct pour les agents.
- Interface FR par défaut, EN disponible.
