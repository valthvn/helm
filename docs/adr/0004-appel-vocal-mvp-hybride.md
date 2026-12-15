# Appel vocal dans le MVP : hybride local-first, à tours de parole

L'**Appel vocal** fait partie du MVP. C'est une conversation plein écran entre l'utilisateur et un **Bot**, à tours de parole (l'utilisateur parle, le Bot répond à voix haute), dont la transcription écrite rejoint le **Thread** du Bot ; le mode full-duplex interruptible viendra plus tard. Le moteur est hybride : par défaut STT `whisper.cpp` et TTS Kokoro/Piper en local sur l'**Environnement** (gratuit, privé, sans clé), avec la possibilité de configurer un fournisseur API tiers (speech-to-text / text-to-speech) dans les réglages.

**Considérations** : Le vocal local évite toute dépendance à un fournisseur payant tout en gardant une porte de sortie qualité via API. Les tours de parole simplifient nettement la gestion des interruptions et de la latence pour un premier jet.
