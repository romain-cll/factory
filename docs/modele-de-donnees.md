# Modèle de données factory

Modèle de la bêta, construit bloc par bloc avec Romain. Postgres, `tenant_id` sur chaque ligne, RLS en filet, archivage plutôt que suppression.

validéen discussionaprès la bêta

## Avancement

1. **Socle** : comptes, workspaces, groupes fait
2. **Agents, workflows, étapes** fait
3. **Déclencheurs et exécutions** fait
4. **Messagerie (canaux, fils, tags), état publié, mémoire de groupe** fait
5. **Réglages en cascade, disjoncteurs, validations** fait
6. **Providers, modèles, secrets** fait
7. **Journal global** fait
8. **Relecture globale** fait

## Diagramme

```mermaid
erDiagram
  ACCOUNTS ||--o{ WORKSPACE_MEMBERS : "appartient via"
  WORKSPACES ||--o{ WORKSPACE_MEMBERS : "réunit"
  WORKSPACES ||--o{ GROUPS : "contient"
  GROUPS ||--o{ GROUP_ACCESS_GRANTS : "ouvre à (plus tard)"
  WORKSPACES ||--o{ SETTINGS : "réglages"
  GROUPS |o--o{ SETTINGS : "niveau groupe"
  WORKSPACES ||--o{ SECRETS : "secrets"
  GROUPS |o--o{ SECRETS : "niveau groupe"
  WORKSPACES ||--o{ CONFIGS : "configs"
  CONFIGS ||--o{ CONFIG_SNAPSHOTS : "versions"
  CONFIGS ||--o{ AGENTS : "modèle de"
  CONFIGS ||--o{ WORKFLOWS : "modèle de"
  CONFIG_SNAPSHOTS ||--o{ AGENTS : "version appliquée"
  GROUPS ||--o{ AGENTS : "contient"
  CONFIG_SNAPSHOTS ||--o{ WORKFLOWS : "version appliquée"
  AGENTS ||--o{ WORKFLOWS : "exécute"
  AGENTS ||--o{ TRIGGERS : "réveillé par"
  WORKSPACES ||--o{ CONNECTIONS : "comptes branchés"
  CONNECTIONS |o--o{ TRIGGERS : "écoute"
  CONNECTIONS ||--o{ EXTERNAL_ITEMS : "reçoit"
  RUNS |o--o{ EXTERNAL_ITEMS : "quarantaine"
  TRIGGERS |o--o{ RUNS : "a lancé"
  AGENTS ||--o{ RUNS : "réveil"
  RUNS |o--o{ RUNS : "parent"
  RUNS ||--o{ RUN_STEPS : "étapes"
  RUNS ||--o{ BUDGET_RESERVATIONS : "réserve"
  GROUPS ||--o{ CHANNELS : "contient"
  CHANNELS ||--o{ CHANNEL_MEMBERS : "membres"
  CHANNELS ||--o{ MESSAGES : "contient"
  MESSAGES |o--o{ MESSAGES : "fil"
  MESSAGES ||--o{ MENTIONS : "tague"
  ACCOUNTS |o--o{ MESSAGES : "écrit"
  AGENTS |o--o{ MESSAGES : "écrit"
  AGENTS ||--o{ MENTIONS : "est tagué"
  ACCOUNTS |o--o{ CHANNEL_MEMBERS : "membre"
  AGENTS |o--o{ CHANNEL_MEMBERS : "membre"
  MENTIONS |o--o| RUNS : "réveille"
  GROUPS |o--o{ MEMORIES : "mémoire"
  RUNS ||--o{ EVENTS : "journal"
  WORKSPACES ||--o{ EVENTS : "journal"
  ACCOUNTS |o--o{ MEMORIES : "mémoire perso"

  ACCOUNTS {
    uuid id PK
    text email UK
    text name
    timestamptz archived_at
  }
  WORKSPACES {
    uuid id PK "= tenant_id"
    text name
    timestamptz archived_at
  }
  WORKSPACE_MEMBERS {
    uuid tenant_id PK,FK
    uuid account_id PK,FK
    text role "owner seulement en beta"
    timestamptz archived_at
  }
  GROUPS {
    uuid tenant_id FK
    uuid id PK "= group_id"
    text name
    text visibility "shared ou isolated"
    timestamptz archived_at
  }
  GROUP_ACCESS_GRANTS {
    uuid tenant_id FK
    uuid group_id FK
    uuid granted_group_id FK
  }
  CONFIGS {
    uuid tenant_id FK
    uuid id PK
    text kind "agent, workflow"
    text name
    text status "draft, active"
    text content "md ou JSON, version de travail"
    text content_hash
    timestamptz archived_at
  }
  CONFIG_SNAPSHOTS {
    uuid tenant_id FK
    uuid id PK
    uuid config_id FK
    text content_hash
    text content "copie exacte, figee"
  }
  AGENTS {
    uuid tenant_id FK
    uuid group_id FK
    uuid id PK
    uuid config_id FK
    uuid config_snapshot_id FK
    text name
    text status
    timestamptz archived_at
  }
  WORKFLOWS {
    uuid tenant_id FK
    uuid group_id FK
    uuid id PK
    uuid agent_id FK
    uuid config_id FK
    uuid config_snapshot_id FK
    text status
    timestamptz archived_at
  }
  TRIGGERS {
    uuid tenant_id FK
    uuid group_id FK
    uuid id PK
    uuid agent_id FK
    uuid workflow_id FK "vide = agent libre"
    text kind "schedule, webhook, connector_event"
    uuid connection_id FK "si connector_event"
    text event_key "ex. event_created"
    jsonb config "cron, filtre..."
    bool enabled
    timestamptz archived_at
  }
  CONNECTIONS {
    uuid tenant_id FK
    uuid group_id FK "vide = workspace"
    uuid id PK
    text kind "model_provider, app"
    text connector_key "ex. google_calendar"
    text name "ex. Agenda perso"
    text secret_name "jeton dans secrets"
    numeric monthly_budget_cap "vide = sans plafond"
    text status
    timestamptz archived_at
  }
  EXTERNAL_ITEMS {
    uuid tenant_id FK
    uuid group_id FK
    uuid id PK
    uuid connection_id FK
    text external_ref "id chez la source"
    text raw "contenu brut, quarantaine seule"
    jsonb extracted "extrait typé, validé"
    uuid run_id FK "run de quarantaine"
  }
  RUNS {
    uuid tenant_id FK
    uuid group_id FK
    uuid id PK
    uuid trace_id
    uuid parent_run_id FK
    text kind "agent, workflow, sub_agent, quarantine"
    uuid agent_id FK
    uuid workflow_id FK "vide = improvise"
    uuid config_snapshot_id FK
    uuid trigger_id FK
    uuid source_message_id FK "tag"
    text status
    text error_code
    text error_message
    bool resumable
    bool external_origin
    timestamptz started_at
    timestamptz ended_at
  }
  RUN_STEPS {
    uuid tenant_id FK
    uuid group_id FK
    uuid id PK
    uuid run_id FK
    text step_key
    text status
    text action_state "pending, done, unknown"
    bool critical
    timestamptz started_at
    timestamptz ended_at
  }
  BUDGET_RESERVATIONS {
    uuid tenant_id FK
    uuid group_id FK
    uuid run_id FK
    numeric max_cost "estimation avant appel"
    timestamptz created_at
  }
  CHANNELS {
    uuid tenant_id FK
    uuid group_id FK "vide si direct"
    uuid id PK
    text kind "channel, direct"
    text name
    timestamptz archived_at
  }
  CHANNEL_MEMBERS {
    uuid tenant_id FK
    uuid channel_id FK
    uuid group_id FK "groupe du membre"
    uuid account_id FK "un des deux"
    uuid agent_id FK "un des deux"
  }
  MESSAGES {
    uuid tenant_id FK
    uuid group_id FK
    uuid id PK
    uuid channel_id FK
    uuid thread_root_id FK "vide = dans le canal"
    uuid actor_account_id FK
    uuid actor_agent_id FK
    text kind "text, approval_request, approval_response"
    text body
    jsonb payload "action, cible, empreinte"
    bool external_origin
    timestamptz created_at
  }
  MENTIONS {
    uuid tenant_id FK
    uuid group_id FK "celui du message"
    uuid message_id FK
    uuid agent_id FK
    uuid run_id FK "le réveil créé"
  }
  MEMORIES {
    uuid tenant_id FK
    uuid group_id FK "vide = workspace ou perso"
    uuid agent_id FK
    uuid account_id FK "mémoire perso"
    uuid id PK
    text name
    text description "une ligne"
    text body "markdown court"
    text category
    text origin "stated, inferred, external"
    uuid[] source_message_ids
    text quote
    date expires_at
    timestamptz edited_by_human_at
    timestamptz archived_at
    text archive_reason
  }
  EVENTS {
    uuid tenant_id FK
    uuid group_id FK
    uuid id PK
    timestamptz created_at "partition par mois"
    uuid trace_id
    uuid run_id FK
    uuid actor_account_id FK
    uuid actor_agent_id FK
    text category "model, tool, guard, message..."
    text type "call, decision, changed..."
    jsonb data "detail, jamais de secret"
  }
  SETTINGS {
    uuid tenant_id FK
    uuid group_id FK "vide = workspace"
    uuid agent_id FK "vide = au-dessus"
    uuid workflow_id FK
    text step_key
    text key
    jsonb value
    timestamptz updated_at
  }
  SECRETS {
    uuid tenant_id FK
    uuid group_id FK
    uuid agent_id FK
    uuid workflow_id FK
    text step_key
    text name
    bytea ciphertext
    int key_version
    timestamptz updated_at
  }
```

## Conventions communes

- validé Chaque ligne porte `tenant_id` (le workspace). Les tables de contenu portent aussi `group_id`. La RLS filtre sur les deux.
- validé Quand une action est faite, la ligne enregistre toujours le workspace **et** l'auteur, sans passer par une jointure. Le reste (nom de l'agent, mission, etc.) se retrouve par liaison.
- validé L'auteur s'écrit avec deux colonnes, `actor_account_id` et `actor_agent_id`, dont une seule est remplie (contrainte CHECK).
- validé Clés étrangères composites `(tenant_id, id)` : la base refuse qu'une ligne d'un workspace pointe vers un agent ou un groupe d'un autre workspace.
- validé Pas de suppression : une colonne `archived_at` (vide tant que l'objet est actif), pour garder les liaisons.
- validé Tout le nommage technique (tables, colonnes, valeurs) est en anglais, en snake_case, tables au pluriel. Les textes affichés restent en français.
- validé Exceptions à l'archivage, supprimées pour de vrai : `settings` et `secrets` retirés (le journal en garde la trace), `budget_reservations` (table vivante). Tout le reste s'archive.
- validé Lignes sans groupe : l'interface voit tout ; un agent lit les réglages et la mémoire du workspace et la tienne, jamais les événements du workspace.
- validé Index de départ, à ajuster à l'usage : `(tenant_id, group_id)` partout, `messages (channel_id, thread_root_id, created_at)`, `runs` actifs (index partiel sur le statut), plein texte (GIN) sur `memories` et `messages`.
- validé On garde le nom `tenant_id` (vocabulaire RLS habituel) ; il pointe vers `workspaces.id`. On le répète sur chaque ligne, avec `group_id`, parce que la RLS filtre ligne par ligne sans jointure. Pour le reste, on ne duplique que si c'est utile.
- validé Identifiants `uuid` v7 (triables par date), et `created_at` sur chaque table, omis du diagramme.

## Bloc 1 · Socle

### accounts

validé

Une personne. Seule table sans `tenant_id`, puisqu'un compte peut appartenir à plusieurs workspaces. RLS : on voit son propre compte et ceux des membres de ses workspaces.

| Champ | Type | Rôle |
| --- | --- | --- |
| id | uuid | Clé primaire |
| email | text | Unique, sert à la connexion |
| name | text | Nom affiché |
| archived_at | timestamptz | Compte fermé, ses traces restent |

### workspaces

validé

L'espace de travail, c'est-à-dire le tenant. Son `id` est le `tenant_id` porté par toutes les autres lignes.

| Champ | Type | Rôle |
| --- | --- | --- |
| id | uuid | Clé primaire, = tenant_id |
| name | text | Nom affiché |
| archived_at | timestamptz | Workspace fermé |

### workspace_members

validé

Table de liaison compte ↔ workspace, posée dès la bêta pour éviter une migration (plusieurs-à-plusieurs plus tard). La bêta reste un outil pour un seul utilisateur : une seule ligne `owner` par workspace, aucune gestion de permissions entre utilisateurs.

| Champ | Type | Rôle |
| --- | --- | --- |
| tenant_id | uuid | Clé primaire avec account_id, vers workspaces |
| account_id | uuid | Vers accounts |
| role | text | `owner` seulement en bêta |
| archived_at | timestamptz | Membre retiré, ses actions restent attribuées |

### groups

validé

Ensemble d'agents qui travaillent ensemble (≈ un service). Son `id` est le `group_id` des lignes de contenu. Lecture : son groupe et les groupes partagés du workspace. Écriture : son groupe seulement.

| Champ | Type | Rôle |
| --- | --- | --- |
| tenant_id | uuid | Vers workspaces |
| id | uuid | Clé primaire, = group_id |
| name | text | Ex. Dev, Community management |
| visibility | text | `shared` (défaut) ou `isolated`. Une liste blanche s'ajoutera plus tard. |
| archived_at | timestamptz | Groupe archivé |

### group_access_grants

après la bêta

Liste blanche : un groupe isolé autorise nommément un autre groupe à le lire.

| Champ | Type | Rôle |
| --- | --- | --- |
| tenant_id | uuid | Vers workspaces |
| group_id | uuid | Le groupe qui ouvre |
| granted_group_id | uuid | Le groupe autorisé à lire |

## Réglages et secrets · la cascade

Une ligne = une valeur posée à un niveau. Plus la ligne remplit de colonnes de niveau, plus elle est précise. Pour une étape, le moteur lit toute sa chaîne (étape → workflow → agent → groupe → workspace) en une requête et garde, pour chaque clé, la valeur la plus précise.

| Niveau | Colonnes remplies | `models.default` |
| --- | --- | --- |
| workspace | tenant_id | Sonnet |
| groupe Dev | + group_id | Opus |
| étape « résumer » | + agent_id, workflow_id, step_key | Haiku |

Résultat : l'étape « résumer » tourne sur Haiku, le reste du groupe Dev sur Opus, tout le reste sur Sonnet.

- validé Réglages et secrets dans deux tables séparées, bâties sur le même principe, traitées pareil à tous les niveaux.
- validé Un agent ne modifie **jamais** un réglage ni un secret. La connexion des agents n'a pas le droit d'écrire dans ces tables. Seule l'interface, utilisée par une personne, écrit. Le bâtisseur peut seulement proposer.
- validé Colonnes de niveau explicites (et non un `target_type` + `target_id` générique), pour que la base vérifie que la cible existe et appartient au même workspace.
- validé Le niveau workspace = une ligne sans `group_id`. Pas besoin du groupe `general` pour ça.
- validé La liste des clés possibles et leur format sont définis dans le code (Zod), pas en base.
- validé Pas de table d'historique : on modifie la ligne en place, et le journal global enregistre qui a changé quoi, l'ancienne et la nouvelle valeur. Pour un secret, le journal note seulement qu'il a changé, jamais sa valeur. Un réglage retiré est supprimé (rien ne pointe vers lui), le journal en garde la trace.
- après la bêta Rôles à la Discord pour les permissions (ce qu'on a le droit de faire), pour les agents puis les humains : `roles`, `role_permissions`, `role_assignments`.

### settings

validé

| Champ | Type | Rôle |
| --- | --- | --- |
| tenant_id | uuid | Toujours rempli |
| group_id | uuid | Vide = niveau workspace |
| agent_id | uuid | Vide = niveau groupe ou au-dessus |
| workflow_id | uuid | Vide = niveau agent ou au-dessus |
| step_key | text | Rempli = niveau étape |
| key | text | Ex. `models.default`, `models.fallback`, `limits.monthly_budget` |
| value | jsonb | Validée par le schéma Zod de la clé |
| updated_at | timestamptz | Dernière modification (l'historique est dans le journal) |

Unicité : une seule ligne par niveau et par clé, avec `UNIQUE NULLS NOT DISTINCT` (deux colonnes de niveau vides comptent comme égales). Qui l'a posée : dans le journal, pas en colonne (une seule personne en bêta).

### secrets

validé

Mêmes colonnes de niveau. La valeur est chiffrée avec la clé maîtresse, rangée hors de la base. Le moteur déchiffre et injecte le secret au moment de l'appel. L'agent ne le voit jamais.

| Champ | Type | Rôle |
| --- | --- | --- |
| tenant_id … step_key | uuid | Comme `settings` |
| name | text | Ex. `anthropic_api_key` |
| ciphertext | bytea | Valeur chiffrée (avec son nonce) |
| key_version | int | Quelle clé maîtresse a chiffré, pour pouvoir la changer |
| updated_at | timestamptz | Dernière modification |

## Bloc 2 · Agents, workflows, étapes

- validé Un agent appartient à un seul groupe et il est unique. S'il sert à deux groupes, on le duplique, ou les groupes échangent par messages directs, selon le besoin.
- validé On distingue la **config** (le modèle réutilisable, au format d'un .md d'agent de Claude, stocké en base) et l'**instance** (l'agent réel, dans un groupe). Une config d'agent « Dev » peut donner 15 agents dans 6 groupes : 15 entités séparées, même config de départ. Même principe pour les workflows.
- validé Un workflow (instance) appartient à un seul agent ; on le duplique si besoin.
- validé **Changé le 3 décembre : c'est la base qui fait foi.** Les configs gardent les formats standards (agents en `.md` avec en-tête YAML, workflows en JSON), mais elles sont stockées dans la table `configs` et modifiées depuis l'interface. Import et export `.md` / JSON à la demande, sans rien perdre. Plus de dossiers ni de `config_path`.
- validé `configs` porte la version de travail. Quand on l'applique à un agent ou un workflow, le serveur crée un **instantané** figé (`config_snapshots`). Un agent reste sur son instantané tant qu'on n'applique pas. Chaque exécution sait quelle version exacte a tourné.
- validé À prévoir dans l'interface : « Cette config a changé. L'appliquer à cet agent ? », avec un bouton, agent par agent. Il apparaît quand l'empreinte de la config ne correspond plus à l'instantané de l'agent.
- validé Les étapes vivent dans le JSON du workflow, chacune avec une clé stable (`step_key`, ex. `summarize`). Réglages, secrets et exécutions visent cette clé.
- validé Modifier la config ne change rien tant qu'on n'applique pas : l'instance tourne sur son instantané. À l'application, le serveur valide le JSON, signale les étapes disparues dont des réglages deviennent orphelins, puis crée le nouvel instantané. Le journal note qui a appliqué, l'ancienne et la nouvelle empreinte. Ce qui a changé se lit en comparant les deux instantanés.
- validé Skills : pas d'instantané ni de version (Claude Code et les autres ne versionnent pas). Le journal note chaque lecture d'une skill (nom + empreinte) et chaque modification (`skill_edit`).
- validé Brouillons d'un agent : il passe par un outil serveur qui crée une ligne `configs` en `status = draft`. Seul toi la passes en `active`. Plus de dossier `drafts/`.
- validé La sécurité est appliquée par le serveur, jamais par le prompt. Le prompt est le client, et on ne confie pas la sécurité au client.
- validé Journal d'événements (pour l'utilisateur, en base) séparé des logs techniques (pour nous, en fichiers). Le journal aura un identifiant de suivi sur chaque événement et sera découpé par mois.

### configs

validé

La config réutilisable (le modèle « Dev »), qui fait foi. Une config peut donner plusieurs agents dans plusieurs groupes. Niveau workspace, sans groupe. Chaque modification est notée au journal (qui, ancienne et nouvelle empreinte).

| Champ | Type | Rôle |
| --- | --- | --- |
| tenant_id | uuid | Son workspace |
| id | uuid | Clé primaire |
| kind | text | `agent` ou `workflow` (revient : plus de chemin pour le déduire) |
| name | text | Ex. « Dev » |
| status | text | `draft` (proposé par un agent) ou `active` |
| content | text | Le `.md` ou le JSON, version de travail, exportable tel quel |
| content_hash | text | Empreinte, comparée à l'instantané des instances |
| archived_at | timestamptz | Config archivée |

### config_snapshots

validé

Copie figée d'une config, prise quand on l'applique à un agent ou à un workflow. Jamais modifiée. Deux instances sur le même contenu partagent le même instantané (même empreinte). Le type se lit sur la config.

| Champ | Type | Rôle |
| --- | --- | --- |
| tenant_id | uuid | Son workspace |
| id | uuid | Clé primaire |
| config_id | uuid | La config d'origine |
| content_hash | text | Empreinte du contenu, pour repérer un changement |
| content | text | Le contenu tel quel, en-tête compris |

### agents

validé

L'agent réel, unique, dans un seul groupe. Ses réglages (modèle, plafonds) viennent de la cascade de `settings`.

| Champ | Type | Rôle |
| --- | --- | --- |
| tenant_id, group_id | uuid | Son workspace et son groupe |
| id | uuid | Clé primaire |
| config_id | uuid | La config qu'il suit, ex. « Dev » |
| config_snapshot_id | uuid | L'instantané qu'il applique |
| name | text | Ex. « Dev du projet X » |
| status | text | `active`, `paused` |
| archived_at | timestamptz | Agent archivé |

### workflows

validé

Même principe que `agents` : une config JSON en base qui fait foi, un instantané appliqué, et l'instance rattachée à un seul agent et à son groupe.

## Bloc 3 · Déclencheurs et exécutions

Repris de l'architecture fonctionnelle validée (carte de l'app, section 8).

- validé `triggers` ne contient que les déclencheurs **configurés** : planning, webhook, événement d'un connecteur. Un tag dans un message, la fin d'un workflow enfant ou une relance manuelle lancent un run directement : le run garde sa source (`trigger_id`, `source_message_id` ou `parent_run_id`).
- validé **Connecteurs ouverts.** Un connecteur (Gmail, Google Calendar, LinkedIn, X, un serveur MCP…) est un module de code qui déclare ses *événements* (entrées) et ses *actions* (sorties). Le catalogue est dans le code, pas en base : ajouter un connecteur = zéro migration.
- validé `connections` : un compte branché (ton Google Calendar), une seule fois, utilisable en entrée **et** en sortie. Un déclencheur écoute un événement de la connexion (`event_key`) ; un agent appelle une action de la même connexion comme un outil (`action_key`, tracée au journal). Rien n'est dupliqué. Rattachée au workspace ou à un groupe, comme les secrets.
- validé `runs` : une ligne par réveil. Les workflows enfants, les sous-agents et la quarantaine sont des runs rattachés au parent, sous le même `trace_id`. `workflow_id` vide = workflow improvisé.
- validé Statuts d'un run : `queued`, `running`, `waiting_validation`, `done`, `failed`, `cancelled`. Une panne n'est pas un statut à part : `failed` + `error_code` (ex. `provider_down`, `budget_exceeded`), `error_message` (libellé lisible) et `resumable` (l'interface affiche « Relancer », reprise à l'étape).
- validé `run_steps` : chaque étape terminée est marquée, pour reprendre à l'étape après une panne. Une action porte son état (`pending`, `done`, `unknown`) et sa criticité.
- validé **`runs` est un état, pas un log.** Une ligne par réveil, modifiée au fil de l'eau (en file, en cours, en attente de validation, terminé…). Le moteur s'en sert pour reprendre, mettre en pause, afficher ce qui tourne. Elle ne contient aucun détail : le détail est dans le journal, dont chaque événement pointe vers son `run_id`. Comme un ticket (son statut actuel) et son historique d'activité.
- validé **Pas de compteur à part : on additionne le journal** (comme Nod, idée de Romain). Chaque appel au modèle est un événement du journal avec son coût. Le disjoncteur fait la somme du mois en cours pour la clé concernée (`connection_id` noté dans `data`) sur l'index partiel des appels de modèle (voir bloc 7), et le découpage par mois limite la lecture au mois courant. Une seule source, rien à garder synchronisé. On n'ajoutera des compteurs (façon LiteLLM) que si une mesure montre que c'est trop lent.
- validé **Réservation avant l'appel** (Nod et LiteLLM) : `budget_reservations`, petite table vivante. Avant un appel, le moteur réserve le coût maximum estimé ; le disjoncteur compte journal + réservations en cours ; la ligne est supprimée dès que le coût réel est au journal. Deux runs en parallèle ne peuvent pas dépasser le plafond ensemble.
- relecture Romain fera une relecture globale du modèle une fois tous les blocs posés.
- validé pg-boss garde sa propre file dans son schéma. `runs` est notre table métier, lisible par l'interface et la RLS.

## Bloc 4 · Messagerie, état publié, mémoire de groupe

Repris de l'architecture validée : canaux à la Slack, fils, un tag réveille seulement l'agent tagué.

- validé `channels`, deux sortes seulement, comme Slack et Discord qui rangent aussi les messages directs dans leurs « conversations » / « channels » : `channel` = le canal que tu vois (#dev, #general), rattaché à un groupe ; `direct` = une conversation privée entre deux membres ou plus, sans groupe propre. L'interface les affiche différemment.
- validé **Pas de passerelle à gérer.** Un échange entre groupes, c'est un message direct entre un agent du groupe A et un agent du groupe B. Les parties prenantes sont dans `channel_members`, chacune avec son groupe. Le serveur voit que les membres viennent de deux groupes et applique les règles strictes (le destinataire accepte l'expéditeur, le gardien juge chaque message). Rien à configurer pour toi.
- validé `channel_members` : comptes et agents (un des deux par ligne), avec le `group_id` du membre. RLS : on voit un canal de son groupe, ou une conversation directe dont un membre est de son groupe.
- validé `messages` : auteur humain ou agent, `thread_root_id` pour les fils, étiquette `external_origin`. Les messages sont du contenu, pas le journal : le journal note seulement qu'un message a été posté, avec son id.
- validé `mentions` : le texte garde le tag (ex. `<@id>`, comme Slack et Discord), et le serveur l'extrait à l'écriture dans une ligne à part. Chez nous un tag réveille un agent : la ligne relie le message au run créé, et sert à filtrer « mes mentions ».
- validé `external_items` : le contenu brut reçu d'une connexion (mail, page, webhook), lisible seulement par les runs `quarantine`. La quarantaine écrit l'extrait typé dans `extracted` (jsonb, format imposé, validé par le serveur) ; seul cet extrait passe aux autres agents.
- validé `permissions.accepted_senders` : réglage (groupe ou agent) qui liste les expéditeurs acceptés d'autres groupes. Selon le contexte, c'est toi ou le gardien qui valide un nouvel expéditeur.
- plus tard `devices` (compte, plateforme, jeton push) quand on fera les notifications mobiles.
- validé **Le gardien juge des actions, pas des messages.** Envoyer un message (`send_message`) est une action parmi d'autres (`pay`, `send_email`, `create_ticket`…). Le gardien regarde sa nature et sa cible : un message dans son groupe passe, un message vers un autre groupe tombe sous les règles strictes, un paiement demande ta validation. Ses décisions vont au journal, rattachées au run.
- validé **Mémoire : table `memories`, une ligne par note** (type Grok Bot, mais sur ton serveur ; ni fichier unique comme Nod, ni SQLite comme OpenBot). Quatre niveaux comme la cascade : workspace, groupe, agent, et toi (`account_id` : nom, fuseau, préférences, lisible par tous tes agents).
- validé Métadonnées inspirées de Claude Code (`name`, `description`, type) et de Nod (origine, sources, citation, expiration, raison d'archivage). `origin` : `stated` (dit par toi), `inferred` (déduit par un agent), `external`. Une note que tu as modifiée (`edited_by_human_at`) ne peut plus être écrasée par un agent.
- validé Un agent écrit librement au niveau de son groupe ou de lui-même, toujours via l'outil serveur (groupe contrôlé, secrets retirés, journal). Aux niveaux workspace et toi, il propose et tu valides : pas de fuite depuis un groupe isolé.
- validé Un écran pour voir, corriger ou oublier chaque note, et un export en `.md` au format Claude.

## Bloc 5 · Disjoncteurs et validations

- validé **Pas de table de validations.** Une demande est un message du fil (`kind = approval_request`) avec l'action exacte, sa cible et une empreinte dans `payload` ; le run passe en `waiting_validation`. La réponse est un message `approval_response` qui vise cette demande. Si l'action change, l'empreinte ne correspond plus et c'est refusé. « À traiter » = les demandes sans réponse.
- validé Qui peut répondre est une règle du serveur, pas une contrainte de la base : la réponse porte son auteur (compte ou agent). En bêta, seul un humain répond ; on pourra l'ouvrir à un orchestrateur plus tard sans migration.
- validé **Règles de permission dans `settings`** (clé `permissions.rules`, liste action + ressource + `allow` / `deny` / `ask`), donc avec la cascade et sans table en plus. Inspiré d'opencode. Un agent ne peut jamais en écrire.
- validé **Mode du gardien (3 décembre)** : réglage `permissions.guard_mode`, posé au niveau workspace et hérité par groupe puis agent via la cascade. `safe` : il demande toujours. `auto` : l'app filtre, et « Autoriser toujours X » ajoute X à la liste blanche, qui est simplement une règle `allow` dans `permissions.rules` (pas de table en plus). `bypass` : tout passe, sauf les actions irréversibles critiques, toujours forcées par les drapeaux du code.
- validé Pas de choix fin des outils à la création d'un agent en bêta : c'est le mode du gardien qui décide.
- validé Boutons d'une validation : **Autoriser une fois**, **Autoriser toujours**, **Refuser**. Seul « toujours » écrit une règle (`allow`). Le reste passe par le gardien, qui refuse ou fait demander. Si ça s'avère peu fiable à l'usage, on ajoutera `ask` / `deny` (simple valeur dans le jsonb, sans migration).
- validé **Les cas graves sont forcés par le code, pas par le jugement du gardien.** Chaque action déclarée par un connecteur porte ses drapeaux (comme les annotations d'outils MCP) : irréversible, payante, parle en ton nom, sortante. La sortie du groupe se calcule en comparant les groupes. Une action d'un outil tiers sans drapeaux est traitée comme dangereuse : toujours à valider.
- validé **Disjoncteurs sans table.** Les plafonds sont des réglages (délégations, profondeur des sous-agents, répliques entre agents). Le moteur vérifie avant chaque action : dépense depuis le journal, compteurs depuis `runs` et `messages`. modifié 2026-12-03 Le budget est un plafond mensuel **par clé API**, colonne facultative `connections.monthly_budget_cap` (vide par défaut), pas un réglage : il appartient à la clé, pas à un groupe ni à un agent. Budgets par workflow ou par exécution : après la bêta. Quand un disjoncteur saute : run en `failed` + `error_code` (`budget_exceeded`, `too_many_replies`…) + notification.
- validé **Familles de réglages par préfixe de clé** : `models.*` (modèle par défaut, de secours), `limits.*` (disjoncteurs), `permissions.*` (règles), etc. Le catalogue dans le code (Zod) donne pour chaque clé sa famille, son type, sa valeur par défaut et sa façon de se combiner : la plupart prennent la valeur la plus précise, `permissions.rules` additionne les règles de tous les niveaux.

## Bloc 6 · Providers et modèles

- validé Pas de table de providers : un provider est une ligne de `connections` avec `kind = model_provider` (Gmail, Calendar… ont `kind = app`). La passerelle modèles ne lit que les providers, les outils des agents que les apps.
- validé Un connecteur par façon de se connecter : clé API (`anthropic_api`, `openai_api`, payé au token) ou abonnement via SDK (`claude_code`, `codex`). Avec un abonnement, le journal note les tokens et un coût estimé ; pas de plafond côté app, la limite est celle de l'abonnement (`monthly_budget_cap` vide).
- validé Liste des modèles et prix dans le module de code du provider ; choix du modèle par les réglages `models.*` (défaut, secours, en cascade).
- à l'implémentation Lire les conditions d'utilisation de chaque abonnement, provider par provider. Brancher le gardien sur les points d'accroche des SDK (Claude Agent SDK : `canUseTool`, hooks, outils autorisés ; Codex à vérifier).

## Bloc 7 · Journal global

- validé Table `events`, en ajout seul, sans secrets : `tenant_id` (le workspace), `group_id`, auteur (`actor_account_id` ou `actor_agent_id`), `trace_id`, `run_id`, `category`, `type`, `data` (jsonb), `created_at`.
- validé Partitionnement natif Postgres par mois sur `created_at` (sans colonne en plus, transparent pour le code). Une requête du mois ne lit que ce mois ; archiver un vieux mois = détacher sa partition.
- validé `category` + `type` sans répétition (`model` + `call`). Le format `model.call` n'existe que dans l'API et le code.
- validé Tokens, coût et modèle restent dans `data`. Index partiel (groupe, date) limité à `category = model` pour les disjoncteurs. Si c'est lent un jour : colonne générée depuis le jsonb, ou table dédiée remplie depuis le journal, sans rien perdre.

## Relecture globale

Réponses de Romain du 1er décembre reportées sur chaque ligne. Relecture close le 1er décembre ; prochaine étape après quelques semaines d'usage : analyse des journaux.

### Incohérences à corriger sur la page

| N° | Constat | Proposition |
| --- | --- | --- |
| R1 | L'intro du bloc 3 dit « tout est proposé », alors que la plupart des points sont validés. | Corriger le texte. appliqué |
| R2 | Le point « Pas de compteur à part » parle d'un index qui contient le coût, alors que le bloc 7 garde le coût dans `data` avec un index partiel. | Aligner sur le bloc 7. appliqué |
| R3 | Les exemples de clés de réglages (`default_model`, `monthly_budget`) ne suivent pas les préfixes validés (`models.default`, `limits.monthly_budget`). | Renommer les exemples. appliqué |
| R4 | Le bloc 2 parle encore de « transmission » entre groupes, abandonnée au profit des messages directs. | Remplacer par « messages directs ». appliqué |

### Trous : ce qui manque dans le modèle

| N° | Constat | Proposition |
| --- | --- | --- |
| R5 | La liste des expéditeurs acceptés (« le destinataire accepte l'expéditeur » entre groupes) n'est rangée nulle part. | Proposé : un réglage `permissions.accepted_senders` au niveau du groupe ou de l'agent, sans table. appliqué |
| R6 | Les contenus externes bruts (mail, page, webhook), lisibles seulement par la quarantaine, et l'extrait typé qu'elle produit ne sont pas modélisés. | Proposé : une table `external_items` (brut, source, connexion) lisible seulement par les runs `quarantine` ; l'extrait typé dans une colonne jsonb de la même ligne, validée par le serveur. appliqué |
| R7 | Les jetons de notification push de tes appareils (mobile) ne sont rangés nulle part. | Proposé : une petite table `devices` (compte, plateforme, jeton push). noté, plus tard |
| R8 | Les brouillons de workflow créés par un agent (validé dans l'architecture) : les dossiers de configs sont hors de portée des agents, donc où va le brouillon ? | Proposé : l'agent passe par un outil serveur qui écrit dans un dossier `drafts/` ; seul toi le promeut en vrai fichier. Depuis le 3 décembre : une config en `draft`. appliqué (disque local en bêta) |
| R9 | Quelle version d'une skill a tourné ? Les agents et workflows ont leur instantané, pas les skills lues pendant un run. | Noter l'empreinte de chaque skill lue dans le journal, et `skill_edit` ; `skill` retiré des instantanés. appliqué |

### Règles techniques à préciser

| N° | Constat | Proposition |
| --- | --- | --- |
| R10 | Unicité des réglages : avec des colonnes de niveau vides, Postgres considère deux vides comme différents, et laisserait passer des doublons. | Utiliser `UNIQUE NULLS NOT DISTINCT` (Postgres 15+). appliqué |
| R11 | Lignes sans groupe (événements du workspace, connexions, réglages globaux, mémoire perso) : qui peut les lire ? | Proposé : l'interface (toi) voit tout ; un agent lit les réglages et la mémoire du workspace et la tienne, mais pas les événements du workspace. appliqué |
| R12 | `mentions` n'a pas de `group_id`, contrairement à la convention. | Ajouter `group_id` (celui du message). appliqué |
| R13 | `run_steps` n'a ni clé primaire ni dates. | Ajouter `id`, `started_at`, `ended_at`. appliqué |
| R14 | Exceptions à « on archive, on ne supprime pas » : `settings`, `secrets` (retirés), `budget_reservations` (vivante). | Les lister noir sur blanc ; tout le reste s'archive. appliqué |
| R18 | Diagramme : sous `messages`, deux liaisons semblaient aller dans le vide (signalé par Romain). La boucle « fil » relie un message à son message racine, dans la même table. Les liens vers l'auteur (compte ou agent) et vers l'agent tagué manquaient. | Corrigé : liens auteur et agent tagué ajoutés. À revérifier. appliqué |
| R15 | Index de base : `(tenant_id, group_id)` partout, `messages (channel_id, thread_root_id, created_at)`, `runs` actifs (index partiel sur le statut), recherche plein texte (GIN) sur `memories` et `messages`. | Valider la liste. appliqué, à ajuster à l’usage |

### Doublons repérés

| N° | Constat | Proposition |
| --- | --- | --- |
| D1 | `settings` et `secrets` gardaient `actor_account_id`, déjà dans le journal à chaque modification. | Retiré. appliqué |
| D2 | `config_snapshots.kind` répétait ce que dit le chemin du fichier. | Retiré. Depuis le 3 décembre, `kind` vit sur `configs` (plus de chemin). appliqué |
| D3 | `tenant_id` / `group_id` répétés partout, `channel_members.group_id`, `group_access_grants.tenant_id`. | Gardés exprès : la RLS filtre chaque ligne sans jointure. validé |

### Points restés « proposé » à confirmer

| N° | Constat | Proposition |
| --- | --- | --- |
| R16 | Auteur en deux colonnes (`actor_account_id` / `actor_agent_id`, une seule remplie) ; clés étrangères composites `(tenant_id, id)` ; identifiants uuid v7 et `created_at` partout ; catalogue des clés en Zod ; application d'un JSON de workflow (validation, réglages orphelins signalés) ; `runs` et `run_steps` ; pg-boss dans son propre schéma. | Valider en bloc ou en partie. validé |

### Repoussé après la bêta, à confirmer

| N° | Constat | Proposition |
| --- | --- | --- |
| R17 | Liste blanche entre groupes (`group_access_grants`), rôles et permissions entre humains, état publié, règles `ask`/`deny`, plusieurs utilisateurs par workspace, compteurs de dépense façon LiteLLM, recherche sémantique (pgvector). | Confirmer que rien de tout ça ne manque à la bêta. validé |