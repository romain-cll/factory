# UI — règles du design system (gpui-kit)

Source de vérité des composants et de l'API : le submodule `docs/reference/gpui-kit`
(exemples + guides design/coding officiels, à faire lire aux agents avant toute tâche UI).

Stack : `gpui-kit = "=0.12.0"` (umbrella gpui-pre + gpui-component + gpui-core), version
épinglée exacte. Un seul crate y touche : `crates/app-design`.

## Règles

**R1 — Import isolé (lint xtask `ui_isolation`).** Aucun `gpui_kit` / `gpui::` /
`gpui_component` / `gpui_base` / `gpui_pre` hors de `crates/app-design`. Les écrans
n'importent que `app_design`, qui réexporte les primitives autorisées (`div`, `Entity`,
`Context`, `Window`, `SharedString`, prelude…).

**R2 — Wrappers typés.** Tout composant tiers passe par un wrapper dans `app-design`
(`AppButton`, `AppInput`, `AppLabel`…) avec une API simple et typée pour notre domaine.
Aucun type de gpui-kit exposé aux écrans (wrappers de vues inclus, pas seulement d'éléments).

**R3 — Thème figé dans app-design.** L'init (`gpui_kit::init`, `Root` par fenêtre via
`open_window`, palette, fonte de base) et les semantic tokens vivent dans
`crates/app-design/src/theme.rs`. Aucun style brut de gpui-kit exposé aux écrans.

**R4 — Zéro literals (lint xtask `ui_isolation`).** Aucun `px(...)` / `rgb(...)` /
`rgba(...)` / `hsla(...)` hors de `app-design`. Couleurs : `cx.theme()` par rôle
sémantique. Tailles/espacements/typo : helpers rem (`gap_2()`, `p_4()`, `text_sm()`,
`w_96()`…). `px()` réservé aux frontières physiques documentées (hairline 1 px, bitmap).

**R5 — Bump isolé (conséquence de R1–R3, testable).** Monter la version de `gpui-kit`
ne doit nécessiter des modifications que dans `crates/app-design` (vérifié par grep :
aucune référence hors de ce crate).

**R6 — Bootstrap.** `app_design::init_app(cx)` une fois dans `Application::run`, avant
toute fenêtre ; `open_window` de gpui-kit pose le `Root` de chaque fenêtre.

**R7 — Patterns gpui.** `SharedString` pour tout texte retenu entre les frames ;
`ElementId` stables sémantiques (jamais le label affiché, jamais d'index de liste) ;
composants contrôlés (valeur en entrée, callback = intent, le owner met à jour puis
`cx.notify()`) ; jamais de `notify` dans `render`.

**R8 — Organisation.** Les features (login, secrets, channels, agents…) sont des
modules de `crates/desktop` (`src/features/…`). On ne split en crate que si un bénéfice
concret apparaît (build, ownership, parallélisme) — pas par défaut.

**R9 — Process par écran.** Avant de dessiner un écran : écrire la tâche primaire, l'objet
vu/modifié, les actions disponibles, les infos de décision, les états vide / chargement /
erreur / offline, et le chemin clavier.

R1, R4 et R5 sont exécutés par `cargo xtask check` (linter `ui_isolation`) ; R2, R3, R6,
R7 sont des règles de revue ; R8 et R9 sont des règles de process.
