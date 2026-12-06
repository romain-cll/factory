# Migrations

Un seul dossier plat (sqlx CLI non récursif), la séparation schéma `core` / `metier` est dans le **nom de fichier** et la **plage de versions** :

- `NNNN_core_*.sql` — identité et transport (accounts, auth_codes, sessions, devices, licenses). Versions **< 1000**. Déployé **partout** : instance métier selfhost **et** serveur central (relais). RLS sur `app.account`.
- `NNNN_metier_*.sql` — tout le modèle métier (workspaces, groups, agents, …, events). Versions **>= 1000**. Déployé **uniquement** sur l'instance qui héberge les données (desktop embarqué / selfhost / instance entreprise dédiée).

Déploiement sélectif (serveur central) : ne copier que les fichiers `*_core_*.sql`.

Les migrations s'appliquent au démarrage de l'API (`cargo run -p api`). En CLI : `sqlx migrate run` depuis la racine du repo.
