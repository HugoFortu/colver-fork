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
| `v1/view.json` | une vue de joueur pendant le jeu, tirée d'une partie réelle |
| `v1/events.json` | un enregistrement de chaque type d'événement, avec ses destinataires |
| `v1/operations.json` | les opérations du journal d'une partie |
| `v1/snapshot.json` | un snapshot de confiance (**serveur seulement**) |

## Conventions

- **Siège** : `"north"`, `"east"`, `"south"`, `"west"`. Sens horaire : le joueur suivant est à
  gauche (`north` → `east` → `south` → `west`).
- **Équipe** : `"ns"` (nord-sud), `"ew"` (est-ouest).
- **Carte** : rang puis lettre de couleur, en majuscules, sans espace. Rangs `7 8 9 10 J Q K A`,
  couleurs `S` (pique), `H` (cœur), `D` (carreau), `C` (trèfle). Exemples : `"JH"` valet de cœur,
  `"10S"` dix de pique.
- **Mode d'atout** : `"spades"`, `"hearts"`, `"diamonds"`, `"clubs"`, `"all_trump"` (tout atout),
  `"no_trump"` (sans atout).
- **Coinche** (niveau d'un contrat) : `"none"`, `"coinche"`, `"surcoinche"`.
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
| Annoncer (premier pli) | `{"type":"announce","announcement":{"kind":"run","suit":"hearts","length":3,"high":"K"}}` |
| Annoncer un carré | `{"type":"announce","announcement":{"kind":"square","rank":"J"}}` |
| Pas d'annonce | `{"type":"no_announcement"}` |
| Prendre (classique, premier tour) | `{"type":"take"}` |
| Choisir l'atout (classique, second tour) | `{"type":"choose_trump","trump":"clubs"}` |

Le schéma décrit la **forme** d'une action, pas sa légalité : un montant, un mode d'atout ou une
générale peuvent être bien formés et refusés par le profil de règles de la partie
(`INVALID_ACTION`). Le profil historique `upstream_legacy` n'accepte que les enchères de 80 à 160
par 10 et le capot, en couleur.

**Annonces** (ANN-03, profils à annonces seulement) : au premier pli, chaque joueur déclare avant de
jouer sa carte, qu'il ait ou non une combinaison. Ses actions légales sont alors `no_announcement`
et ses annonces possibles (la meilleure de sa main et ses ex æquo) ; une carte est refusée
(`INVALID_ACTION`) tant qu'il n'a pas déclaré, une déclaration hors de ce moment aussi. Une suite
s'écrit par sa couleur, sa longueur (3 à 8) et sa plus haute carte dans l'ordre naturel
7 8 9 10 V D R A (`high`, code de rang `7` … `10`, `J`, `Q`, `K`, `A`) ; un carré par son rang.

**Prise de la belote classique** (CLA-01, profils classiques seulement) : chacun reçoit cinq cartes
et une carte est retournée, publique (`turned_card` dans `deal_started` et dans la vue). Phase
`take_round_1` : chacun à son tour, depuis le joueur à gauche du donneur, `take` (atout = couleur de
la retourne) ou `pass`. Si tous passent, phase `take_round_2` : `choose_trump` d'une autre couleur
ou `pass`. Huit passes : donne annulée (`deal_ended`, `voided`). Le premier qui prend clôt la prise :
`contract_set` avec un contrat `{"kind":"take","trump":…}`, qui n'est jamais une enchère, puis un
`hand_dealt` privé par siège avec sa main complète de huit cartes (le preneur a la retourne). Les
cartes du talon n'apparaissent dans aucune vue ni aucun événement avant d'être distribuées ; seul le
snapshot de confiance les garde (`turned_card`, `talon`, dans l'ordre de distribution).

## Vue d'un joueur

`observe(seat)` renvoie tout ce que ce siège a le droit de voir, et rien d'autre : sa main
(`own_hand`), le nombre de cartes de chaque siège (`hand_sizes`), les paroles de la donne
(`bids`, prise classique comprise), le contrat (`contract`, avec `bidder` et `coinche`), la
retourne en classique (`turned_card`, absente ailleurs), le pli en cours (`current_trick`,
cartes dans l'ordre de jeu à partir du meneur) et le dernier pli terminé (`last_trick`, avec
`winner`), les plis et points de cartes ramassés (`tricks_won`, `trick_points`), les belotes
annoncées (`belotes`), les déclarations d'annonces (`announcements`, absent sans déclaration), les
scores (`match_scores`, `deals`), le gagnant éventuel (`winner`) et ses actions légales
(`legal_actions`, vide si ce n'est pas son tour).

Une ligne d'`announcements` par siège qui a déclaré : `seat`, `nature` (`"tierce"`, `"cinquante"`,
`"cent"`, `"carre"`, ou `null` pour « pas d'annonce »), et, selon ce que le siège qui regarde a le
droit de savoir, `announcement` (la sienne toujours ; celles des autres seulement si elles sont
retenues), `retained` (après la résolution) et `points` (annonce retenue). Avant la fin du premier
pli, personne ne voit plus que la nature des annonces des autres.

Une vue ne contient **jamais** une carte non jouée d'un autre siège, la graine ni l'état du
générateur. La vue complète est envoyée à la connexion et à la reconnexion ; les événements
donnent ensuite le détail de chaque opération.

## Événements

Chaque opération acceptée renvoie une transition : `{"revision": 13, "events": [...]}`. Chaque
événement a des destinataires : `"public"` (tous les sièges) ou `{"seat":"south"}` (ce siège
seulement).

| Événement | Destinataires | Contenu |
|---|---|---|
| `deal_started` | public | numéro de donne, donneur ; en classique, la retourne (`turned_card`) |
| `hand_dealt` | **privé** : le siège concerné | les 8 cartes de sa main ; en classique, ses 5 cartes, puis ses 8 après la prise |
| `player_acted` | public ; **privé** pour une déclaration d'annonce | siège et action |
| `contract_set` | public | contrat à la clôture des enchères |
| `announcement_proposed` | **privé** : le siège concerné | ses annonces possibles, à la clôture des enchères (vide : rien) |
| `announcement_declared` | public | siège et nature de sa déclaration (`null` : pas d'annonce) |
| `announcements_resolved` | public | à la fin du premier pli, les seules annonces retenues : siège, annonce, cartes, points |
| `belote` | public | siège ; `rebelote` à la seconde carte |
| `trick_won` | public | numéro du pli, meneur, cartes, gagnant |
| `deal_ended` | public | résultat de la donne (annulée ou non) et scores du match |
| `match_ended` | public | équipe gagnante et scores finaux |

Aucun événement public ne contient une carte non jouée, sauf les cartes des annonces retenues, que
`announcements_resolved` montre (ARB-03). Événements privés : `hand_dealt`, `announcement_proposed`,
et `player_acted` d'une déclaration d'annonce.

## Journal et snapshot (côté serveur)

Le **journal** d'une partie est la suite de ses opérations acceptées :
`{"op":"action","seat":"south","action":{…}}` ou `{"op":"start_next_deal"}`. Rejoué dans l'ordre
depuis la graine (`Match::replay`), il redonne exactement le même match.

Le **snapshot de confiance** (`Match::snapshot`, `Match::restore`) sert à reprendre une partie après
un redémarrage. Il contient la version du format (`snapshot_version`), le moteur qui l'a produit
(`engine`, informatif), les règles du match (`ruleset` : profil et options, voir
`docs/rules/house-rules.md` §1.2) et leur empreinte (`ruleset_fingerprint`), la révision, l'état du
générateur (`rng_state`, en chaîne décimale), le numéro et le donneur de la donne en cours, les
**mains au début de cette donne**, ses actions, et les donnes précédentes. La restauration rejoue les
actions de la donne par le chemin validé : un snapshot incohérent est refusé (`INVALID_SNAPSHOT`),
une autre version de format, ou des règles dont l'empreinte a changé depuis le snapshot, aussi
(`SNAPSHOT_INCOMPATIBLE`) ; un profil que le moteur ne joue pas donne `UNSUPPORTED_RULESET`.
Format actuel : `snapshot_version` 2 (RUL-01).

Le snapshot et la graine ne sont **jamais** envoyés à un client : ils révèlent toutes les mains,
présentes et futures.

## Erreurs

`{"code":"NOT_YOUR_TURN","message":"it is not this seat's turn"}`. Le message est fixé par le code
et ne contient jamais d'information privée ; l'interface traduit le **code**. Codes v1 :
`NOT_YOUR_TURN`, `INVALID_ACTION`, `WRONG_PHASE`, `STALE_REVISION`, `MATCH_OVER`,
`UNSUPPORTED_RULESET`, `SNAPSHOT_INCOMPATIBLE`, `INVALID_SNAPSHOT` (ces deux derniers ne concernent
que le serveur).

## Depuis Python

`colver.session` (crate `colver-py`, SES-06) expose `Match`, `Transition`, `Bot` et
`SessionError`. Les objets y ont exactement la forme décrite ici (`dict`, `list`, `str`, `int`) ;
un refus lève `SessionError`, dont `code` et `message` suivent la section « Erreurs ». Une action
ou une opération mal formée est refusée avec `INVALID_ACTION`, un snapshot mal formé avec
`INVALID_SNAPSHOT`. `Bot.decide` libère le GIL pendant le calcul. Exemple complet :
`scripts/session_demo.py`.

## Versionnage

`schema_version` vaut `1`. Sont **compatibles**, sans changement de version : ajouter une valeur à
une énumération (phase, code d'erreur…), un type d'action, ou un champ facultatif. Un client doit
donc traiter une valeur inconnue sans planter (l'ignorer, ou se resynchroniser). Renommer ou
supprimer une valeur, ou changer la forme d'un type existant, incrémente la version et ajoute un
dossier `v2/`.

Les indices internes du moteur (cartes 0–31, actions d'enchères) ne font pas partie du
schéma JSON. Leurs seules tables de conversion sont `src/legacy.rs` (schéma d'actions v1) et
`src/bid_index.rs` (schéma d'actions v2).

## Indices d'enchères du moteur (schéma d'actions v2, ACT-01)

Ce versionnage est **distinct** de `schema_version` : il numérote les actions d'enchères pour le
moteur, les bots et les modèles (`colver_core::bid_schema`). Il n'apparaît pas dans le JSON.

- **v1** (`BID_ACTION_SCHEMA_V1`, 43 actions, masque `u64`) : l'espace historique de Colver
  (`engine/bidding.rs`). Tous les modèles publiés l'utilisent.
- **v2** (`BID_ACTION_SCHEMA_V2`, 69 actions, masque `BidMask`, un `u128`) : l'espace commun à toutes
  les variantes de coinche et de contrée. Les 43 indices v1 y gardent leur indice et leur sens.
  Les nouvelles formes s'ajoutent à la suite.

| Indices | Action | Exemple JSON |
|---|---|---|
| 0 | passe | `{"type":"pass"}` |
| 1–36 | points 80–160 à une couleur : `1 + 4 × montant + couleur` (montant 0 = 80 … 8 = 160 ; couleur 0 = ♠, 1 = ♥, 2 = ♦, 3 = ♣) | 100 ♥ → 10 |
| 37–40 | capot à une couleur (♠ ♥ ♦ ♣) | capot ♠ → 37 |
| 41 | coinche (ou contre) | |
| 42 | surcoinche (ou surcontre) | |
| 43–51 | points 80–160 à tout-atout | TA 80 → 43 |
| 52–60 | points 80–160 à sans-atout | SA 160 → 60 |
| 61, 62 | capot à tout-atout, à sans-atout | |
| 63–66 | générale à une couleur (♠ ♥ ♦ ♣) | |
| 67, 68 | générale à tout-atout, à sans-atout | |

Le masque légal d'une position (`legal_bid_mask`) est l'intersection de trois masques :

1. **l'état** : il faut une enchère strictement supérieure, et seul un adversaire peut coincher ;
2. **le profil** (`BidMask::for_rules`) : il contient toujours les 43 actions v1, plus les 20
   points et capots TA/SA si l'option tout-atout/sans-atout est active, plus 4 générales (ou 6
   avec TA/SA) si l'option générale est active ;
3. **le moteur** (`ENGINE_SUPPORTED`) : les formes qu'il sait jouer, soit les 69 depuis TRU-04.

Sous `upstream_legacy`, et sous tout profil sans générale ni TA/SA, le masque v2 vaut exactement
l'ancien masque `bidding::legal_bids`. Avec TA/SA, une enchère à tout-atout ou sans-atout se juge au
montant seul, comme une couleur : même montant interdit quel que soit le mode, capot TA/SA tant
qu'aucun capot n'est annoncé (TRU-04). Avec la générale, le masque ajoute les indices 63–66 (et 67,
68 avec TA/SA) tant qu'aucune coinche n'est en cours : la générale passe au-dessus de tout contrat, capot compris, clôt aussitôt les
enchères (ARB-11), ne se coinche pas (ARB-10), et son déclarant entame (ARB-07). La belote
classique n'a pas d'enchères : son masque est vide, et sa prise aura son propre espace (CLA-01).
Les annonces (suites, carrés) ne sont pas des enchères.

`colver-session` convertit dans les deux sens : `Action::to_bid_index_v2` et
`Action::from_bid_index_v2` pour v2, et `src/legacy.rs` pour v1. `Match::legal_actions` et
`apply_action` passent par le masque v2, et une enchère s'applique par `bid_schema::apply_bid`.
`GameState::legal_actions` et `GameState::step` restent au schéma v1 : ils ne proposent ni la
générale ni les enchères TA/SA.

Les bots du moteur décident et observent les enchères au schéma v2 depuis TRU-06 : ils annoncent
TA et SA, répondent aux enchères TA/SA et jouent ces contrats avec leur joueur principal, source
`primary`. Ils n'annoncent pas la générale. Dans un match dont les enchères dépassent le schéma v1
(TA, SA ou générale), une spec à modèle ou à mondes playgen, entraînés sous `upstream_legacy`,
n'est pas consultée : le secours heuristique joue, source `fallback`, raison `no_primary`.

**Coût** (`cargo run -p colver-core --bin bench --release`, Apple Silicon, 28 décembre 2026,
100 000 positions d'enchères aléatoires × 20) : 3,7 ns par appel pour `legal_bids`, 3,8 ns pour
`legal_bid_mask`.
