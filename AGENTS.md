# AGENTS.md — consignes pour les agents IA travaillant sur ce dépôt

Projet Factory : orchestrateur d'agents IA autonomes. Monorepo Cargo : `crates/api` (Axum+Tokio+sqlx), `crates/desktop` (GPUI), `crates/shared` (types/erreurs), `crates/xtask` (tâches). Mobile React Native plus tard, hors périmètre bêta.

Vocabulaire : un **groupe** réunit des **agents**, chaque agent exécute des **workflows** composés d'**étapes**. Cascade des réglages : global → groupe → agent → workflow → étape.

## Modèle économique (décisions structurantes, actées dès le départ)

Open source Apache-2.0 (`LICENSE` à la racine) + SaaS hybride : monétisation sur l'hébergement et la gouvernance, jamais sur l'inférence. Solo self-host gratuit et complet (BYOK/BYOS). Teams payant hébergé. Entreprise différé mais architecturé.

Règle directrice : **tout ce qui est structurel se décide maintenant, tout ce qui est commercial se décide quand les clients le demandent.**

Les 5 points d'architecture, en vigueur dès le jour 1 :

1. Modules équipes/entreprise isolés dans `crates/modules/teams` et `crates/modules/enterprise`, activables par feature flags. Aucun code teams/enterprise éparpillé dans le cœur (appliqué par le linter `xtask`) : seul le point d'extension `crates/api/src/modules/` peut y faire référence.
2. Feature flags + clé de licence : la mécanique existe dès le début (schéma `core`, table `licenses`, vérification Ed25519 offline avec clé publique embarquée), mais dort tant qu'aucune licence n'est émise. La clé privée de signature ne vit jamais dans le repo ni dans le binaire : hors ligne, sur la machine de l'éditeur, utilisée uniquement par l'outil interne de génération de licences.
3. Multi-tenant natif : le workspace (`tenant_id`) est l'entité de premier niveau, présente sur chaque ligne métier.
4. Secrets découplés : chiffrés en base (`secrets`), clé maîtresse hors base, jamais en clair dans un fichier de config. Local en solo, centralisé avec droits et audit en équipe.
5. Auth abstraite : trait `IdentityProvider` (shared), remplaçable — local d'abord, OIDC/Entra plus tard.

## Ordre de priorité (pyramide inversée)

Quand tu corriges ou ajoutes quelque chose, investis dans cet ordre :

1. Architecture / design d'API dans le code (le code rend l'erreur impossible)
2. Lint rules + types + tests (déterministe, rejoué à chaque build)
3. Vérification runtime (l'agent exécute le code)
4. Vérification formelle / property-based
5. Prose (ce fichier) en dernier — seulement pour ce qui exige du jugement

## Règles dures (appliquées par `cargo xtask check`, bloquantes)

- Aucun commentaire `//` ou `/* */` dans le code. Doc `///` / `//!` autorisée et attendue sur le code public. Un commentaire n'est jamais une excuse pour un mauvais code : renomme, refactorise.
- Aucun `#[allow(...)]`. Corrige la cause.
- Aucun `unwrap` / `expect` / `panic!` / `todo!` / `unimplemented!` / `dbg!` hors tests (`#[cfg(test)]` et `tests/` sont les seuls endroits tolérés).
- Aucun `unsafe`.
- Aucun `println!` / `eprintln!` dans `api`, `desktop`, `shared` : utiliser `tracing`.
- Erreurs typées avec `thiserror` (`AppError` dans `shared`). `anyhow` uniquement au point d'entrée (`main`).
- Toute donnée entrante est validée : `serde` + `validator` avant usage.
- Tests de logique métier uniquement, dans `shared` et `api` (`cargo nextest run -p shared -p api`). Jamais de test d'UI : `desktop` est exclu de la suite de tests.

## Processus : un problème détecté devient une règle écrite

Quand tu vois un agent (ou un humain) faire une erreur :

1. Transforme la correction en check déterministe : une règle clippy, une règle du linter `xtask` (`crates/xtask/src/no_comments.rs`), ou un test.
2. Ne rajoute jamais "ne fais pas ça" en prose dans ce fichier — ce n'est pas exécutable.
3. Nettoie aussi l'existant qui viole la règle (les agents copient les patterns établis : le codebase est un jardin, zéro anti-pattern, zéro workaround, zéro dette technique laissée).

## Priorisation (comment on construit, ordre acté dans docs/priorisation.md)

1. On ne pose une table/un bloc que si son contenu est stable à ~90% : les migrations sont additives, ce qui enferme c'est les renommages et les FK posées tôt vers des concepts flous. On pose le stable, on reporte le flou.
2. Le MCD (`docs/modele-de-donnees.md`) est la carte de tout : aucune table ne sort du MCD sans y être documentée d'abord, chaque table garde son statut (`fait` / `bêta` / `après bêta` / `plus tard`).
3. On sert le but, pas le MCD : jalon 1 = un appel modèle journalisé avec son coût, jalon 2 = un agent qui tourne seul.

## Git : trunk-based, `main` protégée

Jamais de push direct sur `main` (protection GitHub : PR obligatoire, CI `check` requise et à jour, force-push interdit, historique linéaire).

Workflow : branche `feat/xxx` (ou `fix/`, `ci/`) → push (le hook `pre-push` lance `cargo xtask check`, voir ci-dessous) → `gh pr create --base main --head <branche>` → attendre le check CI vert → `gh pr merge --squash --delete-branch` → `git checkout main && git pull --rebase origin main`.

Hooks git versionnés dans `hooks/`, activés par `.envrc` (`git config core.hooksPath`) : `pre-commit` impose Conventional Commits (`type(scope): description`, vérifié par `cargo xtask lint-commit`), `pre-push` lance `cargo xtask check`. `core.hooksPath` est un réglage par clone : sans `.envrc`/direnv, penser à `git config core.hooksPath "$PWD/hooks"` après un clone.

## Commandes

```bash
cargo xtask check        # lancé automatiquement par le hook pre-push : fmt + clippy -D warnings + no-comments + module-isolation + ui-isolation + nextest
cargo nextest run -p shared -p api -p xtask   # tests de logique métier + tests des linters xtask
cargo run -p api         # API sur http://127.0.0.1:8080 (Postgres sur 127.0.0.1:5434, voir .env)
cargo run -p desktop     # client GPUI
```

Base de dev : `docker compose up -d postgres` (les variables viennent du `.env` à la racine, git-ignoré), puis `sqlx database create && sqlx migrate run`. Le `.env` est exporté automatiquement dans le shell par **direnv** (`.envrc` committé, `brew install direnv`, hook zsh, `direnv allow` à la racine) — aucun export manuel. Compilation sans base : `SQLX_OFFLINE=true` (requêtes pré-vérifiées dans `.sqlx/`).
