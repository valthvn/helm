# Exécution par harness uniquement, sans dépendance à Grok ni recherche X

Les **Bots** et **Workers** de Helm ne s'exécutent que via des **Harness** installés sur l'**Environnement** (CLIs et agents ACP), avec les abonnements ou clés de l'utilisateur. Helm n'ajoute pas de fournisseur d'API de modèle direct pour les agents, ni d'outil de recherche X : aucune fonctionnalité ne doit dépendre de Grok ou de xAI. Le harness Grok Build reste présent dans le code comme adaptateur optionnel désactivé par défaut, sans être testé ni mis en avant. Les harness first-class testés au MVP sont Claude Code, Codex, OpenCode et ACP ; Cursor, Antigravity, Kiro, Pi, Muse et fx restent hérités mais non testés.

**Considérations** : L'outil `x_search` de l'API xAI est performant mais payant à l'usage et lié à un fournisseur ; l'utilisateur a préféré s'en passer. L'appel vocal n'est donc pas un fournisseur d'agent : c'est une couche STT/TTS posée au-dessus du texte du harness.
