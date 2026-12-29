# Journal de pilotage

Déroulé des tickets menés en autonomie depuis le 29 décembre 2026 : branche, PR, état de la CI,
fusion dans master, et surtout les **imprévus** (CI en échec, conflits, quota GitHub Actions,
rebase difficile, écart avec le texte d'un ticket). Les choix techniques restent dans
`docs/journal-technique.md`, les règles dans `docs/rules/house-rules.md` §9.

Règle de conduite, fixée par le propriétaire le 29/12/2026 : coder le ticket, pousser, ouvrir la
PR, vérifier la CI sur GitHub, fusionner soi-même dans master si tout est vert, puis enchaîner sur
le ticket suivant. S'arrêter et demander seulement pour créer un nouveau ticket ou en cas de point
bloquant. Jamais de fusion avec une CI rouge ou absente.

Une PR ne peut pas consigner sa propre fusion : l'entrée d'un ticket est complétée (CI, fusion)
dans la branche du ticket suivant.

## Entrées

### 29/12/2026 · Mise en place
- PR #28 (TRU-05 et ajout du ticket TRU-07) : déjà fusionnée par le propriétaire (149fda8), CI
  verte (« Rust — check & tests », « La roue se construit, et sans le site »).
- TRU-07 rebasé sans conflit sur master (149fda8).
- `master` n'a pas de protection de branche : la fusion par `gh pr merge` ne demande pas de revue.

### TRU-07 · Joueurs heuristiques et croyances en TA/SA
- Branche `feat/trump-modes-players`. Tests locaux : moteur 485 réussis / 0 échec / 56 ignorés,
  session 68 réussis.
- Écart avec le texte du ticket : `game_replay` ne suit pas le plafond TA (voir
  `docs/journal-technique.md`, section TRU-07).
- PR #29 : CI verte (« Rust — check & tests » ~25 min, « La roue se construit » 53 s), fusionnée
  le 29/12/2026 (8ede909).

### TRU-06 · Heuristique d'enchères TA/SA
- Branche `feat/trump-modes-bid-heuristics`, partie de TRU-07 puis rebasée sur master après la
  fusion de #29, sans conflit.
- Imprévu de périmètre : les bots, la boucle de l'arène et la session ne parlaient qu'au schéma
  d'enchères v1 (43 actions). Annoncer TA/SA demande de faire passer des indices v2 du joueur
  jusqu'à la boucle de match. Le travail est fait dans ce ticket, sans en créer un nouveau.
- Tests locaux : moteur 491 réussis / 0 échec / 56 ignorés (corpus compris), session 69, tests
  Python de la session 8.
- Imprévu de test : la main « longue couleur à pique » d'un test valait aussi SA 110 (V9A10R♠ +
  A♥), ce qui se défend ; remplacée par une main nettement couleur. Maxi annonçait 120 cœur avec
  V9 secs et quatre valets : à montant égal, la couche choisit désormais TA/SA.
- Mesure en arène rejouée sur le commit propre (bc633b6), résultats identiques au premier passage.

- PR #30 : CI verte (« Rust — check & tests » 9 min 28 s, « La roue se construit » 1 min 2 s),
  fusionnée le 29/12/2026 (3590e16).

### ANN-01 · Détection des combinaisons d'annonces
- Branche `feat/announcements-detection`, partie de TRU-06 avant sa fusion puis rebasée sur
  master (3590e16), sans conflit. Tests locaux : moteur 494 réussis / 0 échec / 56 ignorés.
- Imprévu mineur : `Suit` n'implémente pas `Hash`, la dérivation a été retirée de `Combination`.
- PR #31 : CI verte (« Rust — check & tests » 9 min 16 s, « La roue se construit » 1 min),
  fusionnée le 29/12/2026 (5c33711).

### ANN-02 · Comparaison et attribution des annonces
- Branche `feat/announcements-compare`, partie d'ANN-01 avant sa fusion puis rebasée sur master
  (5c33711), sans conflit. Tests locaux : moteur 497 réussis / 0 échec / 56 ignorés.
- **Règle ajoutée par la politique de repli, à valider par le propriétaire : ARB-14** (ordre des
  carrés de même valeur, A > 10 > R > D > V > 9 ; en SA, R > D > V > 9).
- Imprévu de test : un de mes attendus était faux (en SA, un carré de 9 vaut 100 et bat un cent ;
  la suite à carreau finissait au roi, pas au 10). Corrigé dans le test, pas dans le code.
- PR #32 : CI verte (« Rust — check & tests » 12 min 34 s, « La roue se construit » 1 min 4 s),
  fusionnée le 29/12/2026 (7422e35).

### ANN-03 · Phase de déclaration
- Branche `feat/announcements-declaration`, partie d'ANN-02 avant sa fusion.
- Tests locaux : moteur 501 réussis / 0 échec / 56 ignorés (corpus compris), session 73, tests
  Python de la session 8, `house_search` 9, `cargo check --workspace --all-targets` sans erreur.
- **Règle ajoutée par la politique de repli, à valider par le propriétaire : ARB-15** (la nature
  déclarée est tierce, cinquante, cent ou carré, sans hauteur ni rang ; « pas d'annonce » commun à
  qui n'a rien et à qui renonce).
- Imprévu : bug trouvé en lisant la vue de session. En générale, les plis terminés partaient du
  joueur après le donneur, au lieu du déclarant. Corrigé dans un commit séparé de la même
  branche, avec un test ; même hypothèse dans `cfn.rs`, laissée pour X-01.
- Imprévu de test : le volume de T13 sous `house_coinche` passait sous le seuil de 10 000 mondes,
  les matchs finissant plus vite ; 16 graines au lieu de 12.
- `GameState` passe de 88 à 92 octets (benchmark : donnes complètes environ +3 %, rollouts sur une
  donne fixe inchangés).

- PR #33 : CI verte (« Rust — check & tests » 12 min 17 s, « La roue se construit » 58 s),
  fusionnée le 29/12/2026 (0ddd7e0).

### ANN-04 · Score avec annonces
- Branche `feat/announcements-score`, partie d'ANN-03 (PR #33) avant sa fusion.
- Constat : les formules avec annonces existaient depuis SCO-01 et S03, S04, S07, S21 passaient
  déjà sur `score_deal`. Le ticket se réduit à faire lire les annonces retenues de l'état par
  `DealOutcome::from_state`, plus des tests de bout en bout.
- Tests locaux : moteur 503 réussis / 0 échec / 55 ignorés (corpus compris), session 73,
  `cargo check --workspace --all-targets` sans erreur.

- PR #34 : CI verte (« Rust — check & tests », « La roue se construit »), fusionnée le
  29/12/2026 (f1b8908).

### ANN-05 · Annonces, bots et recherche
- Branche `feat/announcements-bots`, partie d'ANN-04 (PR #34) avant sa fusion ; rebasée sur
  `master` après la fusion, sans conflit.
- Tests locaux : moteur 505 réussis / 0 échec / 55 ignorés (corpus compris), session 73,
  `cargo check --workspace --all-targets` sans erreur.
- Imprévu : `arena paired` forçait `announcements: false` pour les profils de tes règles. Ma
  première mesure (« règles 8 ») s'est donc faite sans annonces. Ajout du drapeau
  `--announcements`, puis nouvelle mesure, avec un témoin à graine égale. L'apport de la
  recherche avec annonces reste dans le bruit (+3,5 points par donne).
- Écart au ticket, assumé : la politique de déclaration reste une règle fixe des boucles,
  sans décision des joueurs (« déterministe au départ : meilleure annonce », comme le ticket le
  prévoit).

- PR #35 : CI verte (« Rust — check & tests » 8 min 18 s, « La roue se construit » 57 s),
  fusionnée le 29/12/2026 (10ed505).

### CON-01 · Profil `house_contree`
- Branche `feat/contree-scoring`, partie d'ANN-05 (PR #35) avant sa fusion ; rebasée sur
  `master` après la fusion, sans conflit.
- Imprévu de règle : la générale annoncée en contrée n'était chiffrée nulle part (ARB-06 ne donne
  que la prime de 350, ARB-07 le barème coinche). Tranché par la politique de repli : ARB-16 au
  §9 de `house-rules.md`, à faire valider par le propriétaire.
- Tests locaux : moteur 511 réussis / 0 échec / 54 ignorés (corpus compris), session 73,
  `cargo check --workspace --all-targets` sans erreur.

- PR #36 : CI verte (« Rust — check & tests » 7 min 45 s, « La roue se construit » 49 s),
  fusionnée le 29/12/2026 (55b2bde).

### CLA-01 · Donne partielle et prise en deux tours
- Branche `feat/classic-deal`, commencée sur CON-01 (PR #36) avant sa fusion, rebasée sur
  `master` ensuite.
- Tests locaux : moteur 519 réussis / 0 échec / 54 ignorés (corpus compris), session 79,
  Python 8, `cargo check --workspace --all-targets` sans erreur. Benchmark sans régression.
- `GameState` atteint 96 octets, le plafond : plus aucune marge pour un champ sans mesure.
- Imprévu : la restauration d'un snapshot passe par `Ruleset::new`, qui refuse les profils
  fermés ; aucun test ne restaurait donc sous tes règles. Ajout de `Match::restore_with`
  (interne, comme `Match::start`), le refus public est conservé et testé.
- Limite assumée jusqu'à CLA-02 : une donne classique ne se marque pas encore ; jouée jusqu'au
  bout dans la session, elle paniquerait (profil fermé, donc inaccessible). Les bots de la
  session passent pendant la prise jusqu'à CLA-03.
- Imprévu de CI (PR #37, premier passage rouge en 22 s) : `classic::deal_random_turn_up` utilisait
  `rand` sans la garde `#[cfg(feature = "rand")]`, alors que la CI vérifie le moteur sans les
  fonctionnalités par défaut. Corrigé dans un commit séparé. Je n'avais lancé en local que
  `cargo check --workspace --all-targets` : désormais je rejoue aussi les deux vérifications
  `--no-default-features` de la CI avant de pousser.

- PR #37 : CI rouge au premier passage (voir l'imprévu ci-dessus), verte après le correctif
  (« Rust — check & tests » 10 min 1 s, « La roue se construit » 1 min 4 s), fusionnée le
  29/12/2026 (7e3064a).

### CLA-02 · Score classique
- Branche `feat/classic-scoring`, partie de CLA-01 (PR #37) avant sa fusion ; rebasée sur
  `master` après la fusion, sans conflit.
- Aucune règle à trancher : §7.3 et ARB-08 couvrent tout (réussite à 82, 81/81 en chute,
  capot +90 des deux camps, annonces du preneur perdues en chute, pas de générale).
- Tests locaux : moteur 523 réussis / 0 échec / 53 ignorés (corpus compris ; plus aucune
  fixture S01–S25 ignorée), session 80, vérifications de la CI (`--workspace`, et les deux
  `--no-default-features`) sans erreur.
- PR #38 : CI verte au premier passage (« Rust — check & tests » 11 min 39 s, « La roue se
  construit » 48 s), fusionnée le 29/12/2026 (b37b2d8).

### CLA-03 · Bots classique
- Branche `feat/classic-bots`, partie de CLA-02 (PR #38) avant sa fusion.
- Imprévu trouvé en mesurant : la première arène classique paniquait en fin de donne passée.
  `score_deal` marquait une donne annulée comme la chute d'un contrat à 0 sous la coinche de
  tes règles ([0, 162]), et la refusait en classique. Défaut antérieur, corrigé dans un commit
  séparé (§7.4 : aucun score). La session n'était pas touchée, et les écarts appariés déjà
  mesurés ne sont pas biaisés : mêmes enchères des deux côtés, donc la donne passée l'est aux
  deux tables et s'annule dans l'écart.
- Mesure : 0 faute sur 2 000 tables, P0 +20,1 par donne [17,5 ; 22,8] ; 15 % de tables
  passées, l'heuristique de prise est prudente et son seuil n'est pas réglé (à signaler).
- Tests locaux : moteur 528 réussis / 0 échec / 53 ignorés (corpus compris), session 80,
  vérifications de la CI sans erreur. Benchmark sans régression.
- Rebasée sur `master` après la fusion de #38, sans conflit. Le code mesuré (3a76e8c) est
  identique, à l'arbre près, au commit rebasé 9e15daf : la mesure porte désormais ce sha.
- PR #39 : CI verte au premier passage (« Rust — check & tests » 9 min 0 s, « La roue se
  construit » 1 min 6 s), fusionnée le 29/12/2026 (026ee0d).

### CLA-04 · Classique avec annonces
- Branche `feat/classic-announcements`, partie de CLA-03 (PR #39) avant sa fusion.
- Aucune règle à trancher (§7.3, ARB-08) et aucun code moteur à écrire : le barème de CLA-02
  et la déclaration d'ANN-03 couvraient déjà le profil. Le ticket se réduit aux tests de bout
  en bout, à l'arène (le profil force désormais les annonces) et aux specs des bots.
- Mesure : 0 faute sur 2 000 tables, P0 +21,4 par donne [18,6 ; 24,2]. Mesurée sur l'arbre
  non commité, dont le code est identique au commit 74ddbd4 porté par la mesure.
- Tests locaux : moteur 530 réussis / 0 échec / 53 ignorés (corpus compris), session 81,
  vérifications de la CI sans erreur.

### Question du propriétaire sur CLA-04
- « Il n'y a jamais d'annonces en belote classique, non ? » : rappel que tes règles prévoient les
  deux profils (§1, §1.2, §7.3, ARB-08) et que la classique se joue traditionnellement avec
  annonces, souvent retirées en concours. Décision du propriétaire (29/12/2026) : **on garde**
  `house_classic_announcements`. La fusion de la PR #40 attendait cette réponse.
- PR #40 : CI verte au premier passage (« Rust — check & tests » 7 min 32 s, « La roue se
  construit » 1 min 10 s), fusionnée le 29/12/2026 (7ba68b9).

### X-01 · CFN v2
- Branche `feat/cfn-v2`, partie de CLA-04 (PR #40) avant sa fusion, rebasée ensuite sur
  `master` sans conflit.
- Choix technique, sans règle de jeu : la v2 enregistre la donne entière (règles, donne,
  retourne, toutes les actions) et la rejoue, faute d'historique des enchères dans l'état.
  `GameState::from_cfn` reste en v1 : la liaison Python ne lit pas la v2, pour ne pas charger
  un profil de tes règles avant leur ouverture.
- Tests locaux : moteur 536 réussis / 0 échec / 53 ignorés (corpus compris), session 81,
  vérifications de la CI sans erreur.
- PR #41 : CI verte au premier passage (« Rust — check & tests » 7 min 40 s, « La roue se
  construit » 1 min 1 s), fusionnée le 29/12/2026 (12709b1). **Fin du lot P0.**

### Lot P1 · Décisions du propriétaire sur l'entraînement
- Sans les sources de l'auteur : renforcement retenu, l'avance sur le calendrier le permet.
- Options écartées par le propriétaire :
  - Mac bridé en journée ;
  - PC fixe sous Windows. Sur sa RX 9070 XT, AMD écrit « No ML training support » pour PyTorch natif, et WSL2 est refusé.
- Retenu (29/12/2026) : **le Mac, la nuit, branché, 3 h au plus par nuit**, local, sans pousser la machine. C'est l'accord durable qu'exige AGENTS.md au-delà de 10 minutes.

### ML-01 · Décision sur le pipeline d'entraînement
- Branche `feat/ml-01`, partie de `master` après la fusion de #41.
- Installation de PyTorch 2.16.0 et NumPy 2.6.0 dans `.venv-train`, le seul usage du réseau.
- Mesure surveillée de 5 minutes sous le harnais : état thermique resté normal, aucune pause, mémoire disponible jamais sous 39 %.
- Imprévus : aucun, hors une erreur de mes propres commandes de test (découpage de variable sous zsh), corrigée avant le commit.
- Rien n'est installé dans le système. L'agent `launchd` ne sera activé par le propriétaire qu'en ML-03, avec une première nuit d'1 h.
- PR #42 : CI verte au premier passage (« Rust — check & tests » 9 min 20 s, « La roue se
  construit » 1 min 0 s), fusionnée le 29/12/2026 (26f538d).

### ML-02 · Schémas versionnés et manifeste
- Branche `feat/ml-02`, partie de `master` après la fusion de #42.
- Imprévus :
  - deux tests mal écrits de ma part, corrigés : second tour de prise trop rare dans l'échantillon, et une spec qui déclarait un profil non couvert, alors que `from_toml_str` la refuse à bon droit ;
  - aucun défaut du moteur.
- L'observation des enchères sous tes règles est reportée en ML-03, où se choisira la méthode d'apprentissage des enchères. Point signalé au propriétaire.
- Tests locaux : moteur 547 réussis / 0 échec / 53 ignorés (corpus compris), session 81, vérifications de la CI sans erreur, `check_export.py` 3/3.
- PR #43 : CI verte au premier passage (« Rust — check & tests » 9 min 7 s, « La roue se
  construit » 1 min 4 s), fusionnée le 29/12/2026 (4639af6).

### Création de `belote-app` (29/12/2026)
- Demandée par le propriétaire après l'état des lieux : dépôt **privé** `HugoFortu/belote-app`,
  avec `AGENTS.md`, README et découpage en tickets (lots 0 à 5 vers le MVP, puis P1 et P2).
- La CI du dépôt privé tournera sur runners Linux seulement, pour tenir dans les minutes gratuites.
  La CI lourde (Rust) reste ici, sur le dépôt public.
- Deux tickets ajoutés au moteur, parce qu'ils bloquent l'app : **REL-01** (roue publiée sur tag)
  et **OPEN-01** (ouverture des profils, sur accord du propriétaire).

