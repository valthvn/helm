# Fork de up.computer (MIT) comme base de Helm

Helm doit réunir orchestration de tâches, bots persistants, gestion de workspace git et UI moderne sans repartir de zéro. Up.computer est un monorepo TypeScript sous licence MIT, lui-même dérivé de T3 Code, qui fournit déjà les tâches/workers/bots, les adaptateurs de harness (dont ACP) et des clients web et desktop. Zuse (Rust) a été écarté : sa licence AGPL-3.0 contraint la distribution, et son avantage de vitesse ne porte pas sur le goulot d'étranglement réel (la latence des modèles/CLI).

**Décision** : Helm est un fork de up.computer, distribué sous MIT. Les identifiants internes de l'amont (`@t3tools/*`, `T3CODE_*`) sont conservés quand ils sont invisibles à l'utilisateur pour limiter le coût de rebranding ; seuls ce que l'utilisateur voit et les identifiants de release portent la marque Helm.

**Considérations** : Repartir de T3 Code seul aurait obligé à réécrire bots, tâches, workers et automations ; un greenfield aurait coûté plusieurs mois avant le premier usage utile.
