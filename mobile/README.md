# Mobile — React Native (Expo), iOS & Android

Prévu pour la **V1** (pas la bêta) : les validations en déplacement, avec notifications actionnables.

- Une seule base de code avec **Expo**.
- Notifications push via le service Expo en bêta, remplaçable par un relais auto-hébergé (ntfy).
- L'app mobile est un simple client de l'API Rust (Axum), comme le desktop.

## Démarrage (quand on s'y met)

```bash
cd mobile
npx create-expo-app@latest . --template blank-typescript
```
