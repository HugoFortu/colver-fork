# Schéma de session — version 1

Vocabulaire JSON partagé entre `colver-session` (Rust) et `belote-app` (backend, mobile).
Les fichiers de `v1/` sont des **exemples de référence** : les tests de la crate
(`tests/schema_examples.rs`) vérifient que chacun se lit dans le type Rust et se réécrit
à l'identique. Les types Rust (`src/types.rs`, `src/error.rs`) font foi.

| Fichier | Contenu |
|---|---|
| `v1/vocabulary.json` | sièges, équipes, couleurs, modes d'atout, phases |
| `v1/cards.json` | les 32 codes de carte |
| `v1/actions.json` | une action de chaque forme |
| `v1/errors.json` | chaque code d'erreur stable et son message |

## Conventions

- **Siège** : `"north"`, `"east"`, `"south"`, `"west"`. Sens horaire : le joueur suivant est à
  gauche (`north` → `east` → `south` → `west`).
- **Équipe** : `"ns"` (nord-sud), `"ew"` (est-ouest).
- **Carte** : rang puis lettre de couleur, en majuscules, sans espace. Rangs `7 8 9 10 J Q K A`,
  couleurs `S` (pique), `H` (cœur), `D` (carreau), `C` (trèfle). Exemples : `"JH"` valet de cœur,
  `"10S"` dix de pique.
- **Mode d'atout** : `"spades"`, `"hearts"`, `"diamonds"`, `"clubs"`, `"all_trump"` (tout atout),
  `"no_trump"` (sans atout).
- **Phase** : `"bidding"`, `"take_round_1"` et `"take_round_2"` (prise en belote classique),
  `"play"`, `"deal_over"`, `"match_over"`.

## Actions

| Action | JSON |
|---|---|
| Passe | `{"type":"pass"}` |
| Enchère chiffrée | `{"type":"bid","contract":{"kind":"points","value":100,"trump":"hearts"}}` |
| Capot | `{"type":"bid","contract":{"kind":"capot","trump":"spades"}}` |
| Générale | `{"type":"bid","contract":{"kind":"generale","trump":"no_trump"}}` |
| Coinche (ou contre) | `{"type":"coinche"}` |
| Surcoinche (ou surcontre) | `{"type":"surcoinche"}` |
| Jouer une carte | `{"type":"play_card","card":"JH"}` |

Le schéma décrit la **forme** d'une action, pas sa légalité : un montant, un mode d'atout ou une
générale peuvent être bien formés et refusés par le profil de règles de la partie
(`INVALID_ACTION`). Le profil historique `upstream_legacy` n'accepte que les enchères de 80 à 160
par 10 et le capot, en couleur.

Les annonces et la prise de la belote classique s'ajouteront comme nouveaux types d'action.

## Erreurs

`{"code":"NOT_YOUR_TURN","message":"it is not this seat's turn"}`. Le message est fixé par le code
et ne contient jamais d'information privée ; l'interface traduit le **code**. Codes v1 :
`NOT_YOUR_TURN`, `INVALID_ACTION`, `WRONG_PHASE`, `STALE_REVISION`, `MATCH_OVER`,
`UNSUPPORTED_RULESET`.

## Versionnage

`schema_version` vaut `1`. Sont **compatibles**, sans changement de version : ajouter une valeur à
une énumération (phase, code d'erreur…), un type d'action, ou un champ facultatif. Un client doit
donc traiter une valeur inconnue sans planter (l'ignorer, ou se resynchroniser). Renommer ou
supprimer une valeur, ou changer la forme d'un type existant, incrémente la version et ajoute un
dossier `v2/`.

Les indices internes du moteur (cartes 0–31, 43 actions d'enchères) ne font pas partie du
schéma. Leur seule table de conversion est `src/legacy.rs`.
