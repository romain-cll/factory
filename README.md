# Factory

Orchestrateur d'agents IA autonomes qui tournent 24 h/24. Monorepo Rust (Cargo workspace) + mobile React Native (V1).

Design : [docs/priorisation.md](docs/priorisation.md) (ordre de construction) et [docs/modele-de-donnees.md](docs/modele-de-donnees.md) (MCD complet).

## Architecture

```
factory/
├── Cargo.toml            # workspace Cargo (3 crates + deps partagées)
├── crates/
│   ├── api/              # Serveur HTTP — Axum + Tokio + sqlx (Postgres)
│   │                     # Tourne embarqué dans le desktop OU en Docker/VPS
│   ├── desktop/          # Client lourd — Rust + GPUI (rendu GPU natif)
│   │                     # macOS / Linux / Windows
│   └── shared/           # Types métier + erreurs typées (thiserror), commun api/desktop
├── migrations/           # Migrations sqlx (RLS, boîte noire, etc.)
├── .sqlx/                # Requêtes vérifiées offline (cargo sqlx prepare)
├── config/               # default.toml + {env}.toml + local.toml (git-ignoré)
├── mobile/               # React Native (Expo) — V1, pas la bêta
├── docker-compose.yml    # Postgres + API, identique local et VPS
└── Dockerfile            # image de l'API
```

Règles de code : `cargo clippy -- -D warnings` bloquant, pas de `unwrap()` hors tests, toute donnée entrante validée par serde, erreurs typées (`thiserror`), `cargo fmt` obligatoire.

## Prérequis

```bash
# Rust (déjà fait) + composants
rustup component add clippy rustfmt
cargo install sqlx-cli --no-default-features --features postgres
cargo install cargo-watch

# Sur macOS, GPUI exige le Metal Toolchain d'Xcode
xcodebuild -downloadComponent MetalToolchain
```

## Démarrage en local

```bash
# 1. Postgres (Docker) — exposé sur 127.0.0.1:5433
#    (5432 est déjà pris par un autre Postgres local sur cette machine)
docker compose up -d postgres     # Postgres 18 (port 5434, lu depuis .env)
# Les variables du .env sont exportées automatiquement dans le shell grâce à direnv
# (brew install direnv, hook zsh, `direnv allow` à la racine — déjà fait ici)

# 2. Base + migrations
sqlx database create
sqlx migrate run

# 3. API (http://127.0.0.1:8080) — dans un terminal
cargo run -p api                  # DATABASE_URL est déjà dans l'environnement (direnv)

# 4. Desktop (GPUI) — dans un autre terminal
cargo run -p desktop
```

Sans base disponible à la compilation, utiliser le mode offline sqlx :
`SQLX_OFFLINE=true cargo check` (les requêtes sont dans `.sqlx/`).

## Commandes utiles

```bash
cargo check --workspace                        # compile check rapide
SQLX_OFFLINE=true cargo clippy --workspace --all-targets -- -D warnings   # lint bloquant
cargo fmt --all                                # formatage
cargo watch -x run -p api                      # reload auto pendant le dev
cargo sqlx prepare --workspace                 # régénère .sqlx/ après une migration
```

## Déploiement (identique local → VPS)

```bash
docker compose up -d           # Postgres + API
```

En bêta, rien n'est exposé sur internet : accès via **Tailscale**. Déménager de PC → VPS = copier la base Postgres et relancer. La config vient de `config/*.toml` + variables `FACTORY__*` (ex: `FACTORY__DATABASE_URL`).

## Cross-compilation (macOS → Linux/Windows)

```bash
rustup target add x86_64-unknown-linux-gnu
rustup target add x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc -p api
```
