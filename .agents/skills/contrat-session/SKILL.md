---
name: contrat-session
description: Procédure pour concevoir ou modifier la crate colver-session (create_match, apply_action, observe, snapshot/restore), ses vues joueur filtrées, événements, codes d'erreur et schémas JSON versionnés partagés avec belote-app. À utiliser pour tout ticket SES-xx ou toute exposition du moteur vers Python/mobile.
---

# Contrat de session

La crate `colver-session` est la seule porte d'entrée « produit » vers le moteur. Le backend
(FastAPI via PyO3) et le futur module natif mobile l'utilisent tous deux ; aucun des deux ne
réimplémente une règle.

## Invariants

1. **Autorité** : `apply_action(seat, action, expected_revision)` vérifie phase, siège, révision et
   légalité avant toute mutation. Une action refusée ne change ni l'état, ni le RNG, ni l'historique.
2. **Codes d'erreur stables** : `NOT_YOUR_TURN`, `INVALID_ACTION`, `WRONG_PHASE`, `STALE_REVISION`,
   `MATCH_OVER`, `UNSUPPORTED_RULESET`… Ils ne contiennent aucune information privée.
3. **Vue filtrée** : `observe(seat)` ne contient que la main du siège, l'historique public, les
   annonces révélées au moment légitime, le contrat, les scores, les actions légales **de ce siège**.
   Jamais la graine, le paquet, les mains adverses, ni les annonces non révélées.
4. **Événements** typés publics et privés ; un événement privé n'est remis qu'à son destinataire.
5. **Snapshot de confiance** : état complet + version moteur + `Ruleset` (avec empreinte) + RNG.
   Il n'est jamais envoyé à un client. Version incompatible → erreur explicite ou migration testée.
6. **Types lisibles** dans les schémas (`"JH"`, `"south"`, `{"type":"bid",...}`), jamais les indices ML.
   Une table de conversion unique vers les indices internes vit dans la crate.
7. **Schéma versionné** (`schema_version`) : tout changement incompatible incrémente la version et
   met à jour les exemples JSON de référence.

## Tests obligatoires

- Round-trip JSON de chaque type (action, vue, événement, erreur).
- Partie complète scriptée : création → donne → enchères → 8 plis → score → donne suivante → fin.
- Action illégale, mauvais siège, révision obsolète, action après fin : état inchangé (comparer le
  snapshot avant/après).
- **Invariance d'information** : deux états qui ne diffèrent que par les mains adverses donnent la
  même vue et les mêmes actions légales pour un siège.
- Snapshot/restore à chaque phase puis poursuite : mêmes vues, mêmes actions, même score final.
- Rejeu du journal d'actions depuis l'état initial = état final identique.

## Frontières

- Pas de HTTP, de base de données, d'horloge murale ni de Python dans la crate. Le hasard est injecté.
- Les minuteurs, salons, sièges humains/bots, reconnexion et persistance appartiennent à `belote-app`.
- Les bindings PyO3 de session sont un adaptateur mince ; libérer le GIL (`allow_threads`) autour
  des calculs de bots et le vérifier par un test de concurrence.
