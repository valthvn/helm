# Helm

Un ADE (Agent Development Environment) web-first : on y invoque des **Bots** par écrit ou en appel vocal, on leur confie des **Tasks** exécutées en arrière-plan par des **Workers**, et on suit leur travail (diffs, terminal, navigateur, PR).

## Language

### Acteurs

**Bot**:
Un coéquipier IA durable doté d'un nom, d'un seul métier, d'une conversation permanente et de sa propre **Mémoire**. On l'invoque par `@nom` ou en **Appel vocal** ; il peut déléguer les gros travaux à des **Workers** sous forme de **Tasks**.
_Avoid_: Assistant, agent, persona, agent personnalisé

**Worker**:
Un montage d'agent sauvegardé (**Harness** et modèle, instructions, **Projet**, déclencheurs) qui prend en charge les **Tasks** correspondantes en arrière-plan.
_Avoid_: Automaton, background agent, subagent

**Harness**:
Un CLI ou runtime d'agent que Helm pilote (Claude Code, Codex, OpenCode, agent ACP…). C'est un attribut de configuration d'un **Bot** ou d'un **Worker**, pas un Bot.
_Avoid_: Provider, bot, backend

### Travail

**Task**:
Une unité de travail (titre, description, statut, tags) destinée à être exécutée en arrière-plan par un **Worker**.
_Avoid_: Job, ticket, issue

**Routine**:
Une programmation récurrente qui crée une **Task** à partir d'un modèle à échéance.
_Avoid_: Automation, scheduled task, cron

**Skill**:
Un ensemble d'instructions réutilisables qu'un **Bot** ou un **Worker** peut invoquer pour exécuter une tâche de façon reproductible.
_Avoid_: Workflow, plugin, prompt

### Conversation

**Thread**:
L'historique durable d'une conversation et du travail associé dans un **Projet**, indépendant du cycle de vie des **Harness**.
_Avoid_: Chat, conversation, session

**Appel vocal**:
Une conversation vocale plein écran à tours de parole entre l'utilisateur et un **Bot**, dont la transcription écrite rejoint le **Thread** du Bot.
_Avoid_: Voice chat, dictée (la dictée est la saisie vocale dans le composer, pas un appel)

**Mémoire**:
L'ensemble des faits propres à un **Bot** — préférences, règles, journal de travail — qu'il conserve d'une conversation à l'autre.
_Avoid_: Contexte, historique, souvenirs

### Espace de travail

**Environnement**:
Un serveur Helm en cours d'exécution avec la machine, les identifiants, les fichiers et l'état qu'il possède. Local au MVP ; cloud ou lié plus tard.
_Avoid_: Hôte, serveur, machine

**Projet**:
Un espace de travail enregistré dans un **Environnement**, enraciné sur un dossier.
_Avoid_: Repo, workspace, dossier
