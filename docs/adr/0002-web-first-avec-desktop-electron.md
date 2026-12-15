# Web-first, avec l'app desktop Electron conservée dès le MVP

Helm vise d'abord le navigateur : un serveur Helm tourne sur la machine de l'utilisateur (l'**Environnement**) et l'interface est une application web installable (PWA). L'app desktop Electron héritée de up.computer est conservée dès le MVP car elle embarque le même serveur et reste le moyen le plus simple de lancer Helm sur un poste sans terminal. Le mode cloud/hybride (environnements distants ou liés) est prévu après le MVP ; la conception local-first et la séparation serveur/clients de l'amont le permettent sans réécriture.

**Considérations** : Supprimer Electron aurait allégé le dépôt mais retiré un point d'entrée desktop déjà fonctionnel ; faire du cloud le mode par défaut aurait contredit l'usage des abonnements et fichiers locaux de l'utilisateur.
