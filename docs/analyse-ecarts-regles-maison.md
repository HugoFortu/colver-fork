# Analyse des écarts — règles maison et Colver actuel

**Date :** 21 décembre 2026  
**Révision inspectée :** `244e842` (master)  
**Entrées :** `cahier-des-charges-technique-belote.md` v0.3, `docs/rules/house-rules.md` v0.3,
`docs/audit-technique.md`, `docs/RULES.md`, `docs/rules-survey/`.  
**Statut :** analyse statique et vérifications ciblées. Aucun code moteur modifié.

Notation : **Conforme** = le code fait déjà ce que demande le règlement maison ;
**Écart** = comportement différent ; **Absent** = rien n'existe. Les références de fichiers sont
relatives à `colver-core/src/`.

## 1. Constats qui changent le plan

1. **Le code d'entraînement n'est pas dans le dépôt.** `bid/mod.rs`, `dmc/mod.rs`, `belief/mod.rs`
   et `playgen/mod.rs` déclarent `bid_candle`, `bumblebid_candle`, `dmc_candle`, `gpu_rollout`,
   `belief_candle`, `playgen::model` et `playgen::gpu`, mais aucun de ces fichiers n'existe, pas plus
   que les binaires `train_*` déclarés dans `Cargo.toml`. Les features `dmc_train`, `playgen_gpu` et
   `gpu_server` ne peuvent donc pas compiler. Le miroir public livre l'inférence, pas l'entraînement.
   Conséquence : AI-03 ne consiste pas à « adapter le pipeline d'origine », il faut **le
   reconstruire** (Candle CPU/Metal, ou PyTorch hors du moteur) ou demander le code à l'auteur.
   C'est une raison de plus pour garder le neuronal en P1.
2. **Le moteur ne valide pas les actions.** `GameState::step` (`engine/game.rs`) délègue sans
   contrôle ; les vérifications de `apply_bid`/`apply_play` sont des `debug_assert!`, absents en
   release. `Env.step` côté Python ne vérifie rien non plus, et `step` sur une donne terminée fait
   `panic!`. Une action illégale corrompt donc l'état. La couche session devra porter toute la
   validation (T12).
3. **La CI ne tournait pas sur le fork** (corrigé par T-002 : gardes retirées, fichier renommé
   `.github/workflows/ci.yml`). Tous les jobs de `.github/workflows/ci-public.yml` et
   `publish.yml` sont gardés par `if: github.repository == 'Avo-k/colver'`.
4. **`cargo check -p colver-core --no-default-features` échouait** (vérifié) : `suit_perm.rs`
   l. 518, 539, 565, 579 utilisaient `rand::Rng` hors feature `rand`. Corrigé par T-003 pour la
   bibliothèque ; les binaires d'outillage gardent leur dépendance à `rand`.
5. **Le profil maison le plus proche de Colver n'est pas `house_contree`.** Le barème historique de
   Colver (« points faits + demandés », C ajouté au preneur) ressemble davantage à la coinche maison
   qu'à la contrée maison, où le contrat réussi n'ajoute pas C (S14). Le nom « contrée » de Colver
   ne doit pas guider la réutilisation.
6. **Les espaces d'actions dépassent 64 bits.** `legal_actions()` renvoie un `u64`. Avec TA/SA et
   générale, la cible de 69 actions d'enchères ne tient plus. Il faut un `u128` ou une
   représentation dédiée, ce qui touche toutes les signatures qui manipulent le masque.
   **ACT-01 (fait)** : ajout du schéma d'actions v2 (69 actions, masque `BidMask` en `u128`) dans
   `engine/bid_schema.rs`, à côté du v1, qui reste en place. `colver-session` l'utilise. Les modèles,
   les observations et `GameState::legal_actions` gardent le v1 tant qu'aucun modèle n'est entraîné
   sur le v2 : une générale (GEN-01) ne s'annonce que par `bid_schema::apply_bid`. Table des
   indices : `colver-session/schema/README.md`.
7. **Le budget `GameState` est serré.** 84 octets aujourd'hui (mesuré par T-001 via
   `get_state_bytes()`) sur 96 autorisés. Or `colver-py` copie l'état brut octet par octet
   (`get_state_bytes`/`set_state_bytes`). Le `Ruleset` complet ne peut donc pas vivre dans
   `GameState` : il faut un identifiant de profil compact (1–2 octets) pointant vers une table
   statique, ou un contexte passé à côté de l'état. **Fait par RUL-01** : `RulesetId` (un octet)
   occupe l'ancien octet de remplissage (décalage 38), qui valait 0 ; `upstream_legacy` vaut 0, donc
   la taille (84 octets) et les octets bruts de l'état historique sont inchangés. **RUL-04** ajoute
   les gagnants des plis (`trick_winners`, 2 bits × 8 plis) à la fin de l'état : 88 octets, aucun
   champ existant déplacé ; il reste 8 octets de marge.

## 2. Écarts de règles, profil par profil

### 2.1 Donne, sens du jeu, valeurs

| Règle maison | Colver | Statut |
|---|---|---|
| Sens horaire, parole et entame à gauche du donneur | sièges `0=N 1=E 2=S 3=O`, suivant `(s+1)%4`, premier joueur `dealer+1` | Conforme sur l'ordre. Le commentaire de `state.rs` dit « à droite du donneur » : c'est une convention d'affichage à fixer dans le schéma de session. |
| Donneur initial aléatoire, rotation y compris donne annulée | `game_loop::play_match` : `dealer = (dealer+1)%4` à chaque donne, annulées comprises ; donneur initial fourni par l'appelant | Conforme (le tirage initial revient à la session) |
| Distribution 3 + 2 + 3 | mélange uniforme puis 8 cartes consécutives | Conforme en distribution (équivalent statistiquement). Seul l'affichage/animation est concerné. |
| Valeurs et forces atout couleur et hors atout | `TRUMP_POINTS`, `PLAIN_POINTS`, `TRUMP_STRENGTH` (`engine/card.rs`) | Conforme |
| TA (6/5/3/1/14/9/0/0) et SA (19/10/4/3/2/0/0/0), 152 + 10 | `enum ContractType { Color(Suit) }` à une seule variante ; `trump_suit()` fait `debug_assert!(trump < 4)` | **TRU-01** : `ContractType::{AllTrump, NoTrump}`, contrat codé `trump` = 4 (TA) ou 5 (SA), valeurs et gagnant du pli par mode. La légalité (TRU-02), les belotes (TRU-03) et les enchères (TRU-04 : masque v2 complet, surenchère au montant seul, contrat vu par la session) sont faites. Le solveur et l'IS-DD à mondes uniformes sont justes en TA/SA (TRU-05, vérifié contre la force brute). Les joueurs heuristiques, les rollouts et les croyances jouent et lisent TA/SA (TRU-07). Les enchérisseurs heuristiques annoncent TA/SA et y répondent au schéma v2 (TRU-06, seuils calibrés au double-dummy) : en arène, 7 % de contrats TA et 8,5 % de SA |

### 2.2 Enchères (BID-01 à BID-11)

| Règle maison | Colver (`engine/bidding.rs`) | Statut |
|---|---|---|
| 80 à 160 par 10, strictement supérieur, couleur indifférente | identique | Conforme |
| Passer puis revenir | aucune restriction | Conforme |
| Pas de surenchère sur sa propre enchère sans enchère intermédiaire | impossible par construction : trois passes ferment avant que le dernier enchérisseur ne reparle | Conforme ; démontré par test dans les trois profils (BID-01) |
| Quatre passes = donne annulée ; trois passes après contrat = fin | identique | Conforme |
| Capot 250 en coinche | `value = 25` | Conforme |
| Capot 260 en contrée | constante 25 | Écart (valeur par profil) ; **BID-01** : codé 25, valeur portée par `BiddingPolicy::capot_value` |
| Générale > capot, valeur 500 | absente | **GEN-01** : codée 50 dans le contrat (`bidding::GENERALE_VALUE`), annoncée par le schéma v2 (indices 63–66), au-dessus de tout contrat sauf après une coinche. **GEN-02** : marquée en coinche selon ARB-07 (S18, S19) |
| Coinche uniquement par un adversaire du dernier enchérisseur, à son tour | identique | Conforme |
| Après coinche : seuls le preneur et son partenaire répondent (ARB-01 pour l'ordre) | les quatre joueurs continuent ; il faut trois passes, dont une du partenaire du coincheur, qui ne peut que passer | Résultat équivalent (le contrat se ferme quand les deux membres du camp preneur ont passé), mais un **tour fantôme** en plus. Il change les séquences d'actions (historiques ML, CFN), pas les issues. À trancher avec ARB-01. **BID-01** : sous tes règles, la parole saute le partenaire du coincheur. |
| Surcoinche termine les enchères | identique | Conforme |
| Multiplicateurs 1/2/4 | `coinche_state` 0/1/2 traduit en ×1/×2/×**3** dans `scoring.rs` | Écart ; **BID-01** : facteurs portés par `BiddingPolicy::multiplier` (×4 sous tes règles), appliqués au score par SCO-01 |
| Coinche d'un capot | permise | Non spécifié pour la générale (voir §4) ; ARB-10 et ARB-11, **GEN-01** : la générale clôt les enchères, personne ne peut la coincher |

### 2.3 Jeu de la carte (PLAY-01 à PLAY-09)

| Règle maison | Colver (`engine/play.rs`, `legal_plays_color`) | Statut |
|---|---|---|
| Fournir ; à l'atout demandé, monter même sur le partenaire | identique | Conforme |
| Couleur demandée absente, adversaire maître : couper, surcouper, sinon **sous-couper obligatoirement** | « ne pisse pas » : si on ne peut pas surcouper, défausse permise à la place de la sous-coupe | **Écart** (ensemble légal plus petit chez toi) ; **fait par PLY-01** sous `LegalityPolicy::House` |
| Couleur absente, partenaire maître : défausse libre ; **si on coupe, monter si possible** | n'importe quelle carte, y compris un atout inférieur alors qu'on pourrait monter | **Écart** (ensemble légal plus petit chez toi) ; **fait par PLY-01** sous `LegalityPolicy::House` |
| Entame libre | identique | Conforme |
| TA : fournir et monter dans la couleur demandée, partenaire compris | absent | **TRU-02** : `legal_plays_all_or_no_trump` ; déduction : vide de la couleur demandée. **TRU-07** : en TA, fournir sous la plus forte carte de la couleur demandée donne aussi le plafond `lead_ceiling` (« rien de plus fort dans cette couleur »), appliqué par les croyances (`CardBeliefs`, `BeliefState`), donc par les mondes pondérés de l'IS-DD ; pas par `game_replay` (playgen seulement) |
| SA : fournir sans obligation de monter | absent | **TRU-02** : fait ; une défausse marque le vide de la couleur demandée |
| Action illégale refusée sans mutation | non vérifiée en release (§1.2) | Écart (couche session) |

Les deux écarts couleur **réduisent** l'ensemble des coups légaux. Comme pour la correction du
1er août 2026 décrite dans `docs/RULES.md`, cela périme pour les profils maison les valeurs DD, pools
pré-résolus, couches de score et modèles. `upstream_legacy` n'est pas touché si la règle passe par
le profil.

### 2.4 Annonces (ANN-01 à ANN-06)

Rien n'existe : ni détection, ni phase de déclaration, ni comparaison, ni score, ni observation.
`grep` sur tierce/carré/suite ne renvoie rien dans `colver-core/src`. C'est le chantier le plus
autonome (fonctions pures) pour la détection et la comparaison, et le plus transversal pour la
temporalité et l'information (machine d'état, vues, déterminisation, observations).

**ANN-01** : `engine/announce.rs` détecte les combinaisons d'une main. Suites maximales sur l'ordre
naturel (7 8 9 10 V D R A), carrés de 9 à A (7 et 8 interdits), chevauchements permis, barème des
carrés par mode (ARB-02). **ANN-02** : `Combination::compare`, `best` et `attribute` (hiérarchie du
§5, ARB-14 pour l'ordre des carrés à 100, attribution au camp strictement meilleur ou aux seules
annonces maximales à égalité). **ANN-03** : phase de déclaration au premier pli (action
`NO_ANNOUNCEMENT` / `ANNOUNCE + k`, exigée par `step_v2` avant la première carte, pour chaque siège),
nature seule publique (ARB-15), résolution à la fin du premier pli dans l'état, masquage dans
`masked_view`, actions, événements et vue de la session. Les boucles et les bots déclarent leur
meilleure annonce par une règle fixe. **ANN-04** : le score d'une donne jouée compte les annonces
retenues (`DealOutcome::from_state`) ; S03, S04, S07, S21 vertes. **ANN-05** : cartes des annonces
révélées imposées aux mondes (`revealed_facts`), annonces dans le score des mondes d'IS-DD
(`world_announcements`), arène avec annonces. Limites connues : les natures ne contraignent pas les
mondes ; les bots déclarent par règle fixe et n'enchérissent pas en fonction de leurs annonces.

### 2.5 Belote

| Règle maison | Colver | Statut |
|---|---|---|
| R + D d'atout chez un même joueur = 20, annonces dans n'importe quel ordre | `check_belote` détecte automatiquement au premier des deux honneurs | Conforme (si ARB-04 confirme la détection automatique) |
| Belote **protégée** pour son camp, même en chute ou contrat multiplié | en chute ou sous coinche, toute la belote va au camp gagnant | **Écart** (score) |
| TA : une belote par couleur, jusqu'à 4 (80 points) | un seul état `belote[team]` lié à l'atout | **TRU-03** : `GameState::all_trump_belotes` (une par couleur), `belote_in_suit`, `belote_bonus` et `final_belote` par couleur ; `belote_facts` couleur par couleur |
| SA : aucune belote | sans objet aujourd'hui | **TRU-03** : `check_belote`, `final_belote` et `belote_facts` ne comptent et ne déduisent rien en SA |

Couplage à surveiller : `play::belote_facts` déduit des contraintes sur les mains cachées à partir
du caractère **obligatoire** de l'annonce (l'absence d'annonce prouve qu'on n'a pas l'autre
honneur). Elle est utilisée par `search/determinize.rs`. Si ARB-04 rendait l'annonce facultative,
ces déductions deviendraient fausses.

### 2.6 Score coinche maison (§7.1) contre Colver

Formules : Colver réussi = `P_T + C + B_T` (non coinché) ou `162|252 + C×mult + toutes belotes`
(coinché) ; chute = `162 + C×mult + toutes belotes`. Pas de seuil de 82, pas d'annonces, capot
réalisé compté 252.

Fixtures du règlement maison, calculées avec le barème Colver actuel (sans annonces, puisque
absentes) :

| Fixture | Attendu maison | Colver actuel | Cause de l'écart |
|---|---|---|---|
| S01 | 212/50 | 212/50 | — |
| S02 | 0/262 | 0/262 | — |
| S03 | 240/62 | 0/282 | annonces absentes (A_T aide à réussir) |
| S04 | 0/242 | 160/82 | seuil de 82 absent |
| S05 | 460/0 | 382/0 | coinché : `M×(P_T+C+A_T+B_T)` contre `162+C×2+B` |
| S06 | 848/20 | 482/0 | ×4 contre ×3, belote défense protégée |
| S07 | 0/564 | 0/402 | chute multipliée en entier : `M×(162+C+…)` contre `162+C×M` |
| S08 | 220/72 | 220/72 | — |
| S09 | 0/262 | 0/262 | même résultat, mais par une autre raison (81 < 100 chez Colver, 81 < 82 chez toi) |
| S10 | 412/0 | 502/0 | capot compté 162 et non 252 |
| S11 | 262/0 | 352/0 | idem, capot spontané |
| S12 | 0/352 | 0/262 | prime défense de 90 absente |
| S13 | 262/0 + générale détectée | 352/0 | capot 162, et aucune détection par joueur |
| S14 (contrée) | 112/50 | 212/50 | la contrée maison n'ajoute pas C |
| S15 (classique) | 82/100 | — | famille absente |
| S16 | 0/282 | 0/282 | — |
| S17 | 424/0 | 362/0 | coinché |

**5 fixtures sur 17 concordent** (barème de Colver). **SCO-01** : la politique `ScoringPolicy::Coinche` rend S01, S02, S05, S06, S08–S13, S16, S17 et S20 exacts ; S03, S04, S07 et S21 aussi, la formule comptant déjà les annonces (leur groupe reste à ANN-04). Le score doit être réécrit comme une politique par profil, l'actuel
devenant la politique `upstream_legacy`.

Une asymétrie volontaire est à verrouiller par les tests : un capot réalisé par le **preneur** ne
rapporte aucune prime (S10, S11 : base 162), alors qu'un capot réalisé par la **défense** rapporte
+90 (S12).

### 2.7 Contrée et classique

- **Contrée maison** : score propre (C non ajouté en réussite, capot 260, bonus de dernier pli 100
  et 350 en capot/générale, ARB-06 pour le multiplié). Réutilise enchères et jeu de la carte des
  autres profils ; ne réutilise pas le barème Colver tel quel. **Fait (CON-01)** : `contree_score`
  dans `engine/scoring.rs`, S14 et S22–S25 vertes ; générale annoncée selon ARB-16.
- **Classique** : absente. Il faut une donne partielle (5 cartes), une carte retournée, deux tours de
  prise (actions `Take`, `Pass`, `ChooseTrump`), une donne complémentaire, et une nouvelle valeur de
  `Phase` (aujourd'hui `Bidding | Playing | Done`). L'état doit garder les 12 cartes restantes et la
  retourne (5 octets, à faire tenir dans le budget). La retourne est une **information publique** :
  la déterminisation doit la placer chez le preneur. **Donne et prise faites (CLA-01)** :
  `Phase::Taking`, actions de prise, retourne et ordre du talon dans `GameState::turn_up`
  (96 octets). **Barème fait (CLA-02)** : `classic_score`, S15 verte. **Bots faits (CLA-03)** : heuristique de prise, retourne
  placée chez le preneur dans les mondes, arène classique sans faute. **Avec annonces (CLA-04)** :
  non-transfert et capot de la défense vérifiés de bout en bout, arène sans faute.

### 2.8 Fin de match

| Règle maison | Colver (`game_loop.rs`) | Statut |
|---|---|---|
| Cible 1000 par défaut, configurable | `MATCH_TARGET = 2000` constant (dupliqué dans `bin/calibrate_winprob.rs`) | Écart |
| Atteindre ou dépasser à la fin d'une donne ; si les deux franchissent, le plus haut gagne | identique | Conforme |
| Égalité : vainqueur de la dernière donne (ARB-09 si donne elle-même à égalité) | égalité attribuée à N-S (`if ns >= ew`) | Écart (biais N-S) ; RUL-03 : le départage suit le profil (`match_end::match_result`), N-S ne reste que pour `upstream_legacy` |
| Donne annulée sans score | identique | Conforme |

## 3. Impacts sur les solveurs, agents et encodages ML

Classés du plus invasif au moins invasif.

1. **Solveur double-dummy (`search/solver.rs`)**
   - L'ordre des coups, le maître du pli, les élagages par équivalence et le crédit d'horizon
     supposent **un seul atout** et réutilisent `TRUMP_STRENGTH` (l. 477-525, 1187-1330, 1512-1545,
     1757-1900). Ce sont des réimplémentations locales de la résolution du pli : TA/SA exigent de les
     paramétrer par mode, pas seulement `trick_winner`.
   - Les bornes codent en dur 152 points restants et un dix de der de 100/10 (l. 968-970), et la
     sortie dérive le camp E-O par `162 - ns` ou `252 - ns` (l. 106-134). Le capot maison coinche à
     162 et la prime défense de 90 changent ces constantes.
   - Le hachage de transposition et l'objectif ne connaissent que les plis par **équipe**
     (l. 1378-1401, 963). Une générale demande les plis par joueur, dans la clé et dans l'objectif.
   - La légalité est appelée depuis `engine` ; les deux écarts PLAY se propageront si le solveur
     appelle bien `legal_plays` partout (à vérifier par test : un coup illégal maison ne doit jamais
     être exploré).
   - **SRCH-01** : bornes et sortie lisent `scoring::{TOTAL_PTS, CAPOT_PTS}` et
     `play::{LAST_TRICK_BONUS, CAPOT_LAST_TRICK_BONUS}`. La valeur DD reste en points de cartes
     du moteur (252 au capot) dans tous les profils, le moteur comptant ainsi partout ; le capot
     de tes règles (162 + 90 en défense) est appliqué par `DealOutcome`, monotone en ces points.
     Une assertion (debug) vérifie chaque coup exploré ; solveur = force brute sur 600 fins de
     donne dans les deux profils. `dd_bid` résout sous les règles de la donne et non plus sous
     celles posées par `setup_dd`. Reste : la sortie E-O de `solve` dérive encore `252 - ns`
     quand `ns == 0`, faux si N-S gagne un pli à 0 point (défaut d'`upstream_legacy`, non corrigé
     pour garder le profil bit-identique). TA/SA restent à faire (TRU-xx). **GEN-03** : la générale
   a sa propre recherche booléenne (`search/generale.rs`), le solveur en points restant inchangé.
2. **IS-DD (`search/is_dd.rs`)** convertit les points de cartes DD en score par monde via
   `scoring::deal_score_delta_with_belote`, qui applique la politique de score du profil du monde
   (RUL-02). Son exactitude repose sur la **monotonie** du
   score en fonction des points du preneur (doc l. 50-56). Annonces et belote se replient en
   constantes, ce qui est compatible ; le seuil de 82 et les multiplicateurs aussi. La **générale**,
   où un pli du partenaire fait chuter, ne l'est pas : elle demande un objectif de solveur dédié.
   **GEN-02** : la générale est marquée, mais un monde lu depuis les points DD
   (`DealOutcome::from_ns_card_points`) n'a pas les plis par joueur : sa générale y est toujours
   chutée. **GEN-03** : IS-DD résout un monde en générale par `search/generale.rs` et le marque
   par `scoring::generale_score_delta_with_belote`.
3. **Espace d'actions d'enchères à 43** : présent dans `bidding.rs`, `bid/bid_obs.rs`,
   `suit_perm::permute_bid_action`, `bid/bid_net.rs` (`NUM_ACTIONS = 43`), `agent/bid.rs`
   (`0..43`), `agent/bid_rollout.rs` (`(1<<43)-1`), `joint_env.rs`, les tokens playgen,
   `colver-wasm` et `Env.action_name`. Ajouter TA/SA/générale invalide tous les modèles d'enchères
   et de playgen, et dépasse 64 bits (§1.6). Le schéma v2 (ACT-01) donne aux nouvelles actions
   des indices de 43 à 68, sans déplacer les anciens. Ces fichiers restent en v1 tant qu'aucun
   modèle n'est entraîné sur le v2.
4. **Canonicalisation « atout en position 0 »** (DMC 411, playgen v1, ordre canonique des
   enchères) et one-hot d'atout à 4 (DMC 415, belief) : sans signification en TA/SA.
5. **Logique de jeu dupliquée hors du moteur**, qui encode « ne pisse pas » ou la montée :
   `belief/card_beliefs.rs` (l. 143-331), `belief/belief_state.rs`, `game_replay.rs`
   (`TrumpCeilingTracker`, l. 492-560), `playgen/infer.rs` (l. 619-760, avec son propre calcul du
   gagnant), `search/rollout.rs`, `bid/maxi.rs`, `rule_player.rs`. **La sous-coupe obligatoire change
   les déductions** (« il a défaussé sans sous-couper, donc il n'a plus d'atout » devient vrai) :
   chacune de ces copies doit devenir dépendante du profil ou être retirée du chemin des profils maison.
   **SRCH-01** : `play::play_deduction` dit, pour les deux légalités, ce qu'un coup révèle (vides,
   plafond d'atout) ; un test prouve qu'elle est exacte (une carte est exclue si et seulement si
   elle aurait rendu le coup illégal). Sous tes règles, `card_beliefs`, `belief_state` et
   `game_replay` l'appellent, et les vides du moteur (`GameState::voids`) incluent l'atout de qui
   défausse sans sous-couper : toute déterminisation les respecte. Les sources de mondes playgen
   (`playgen/infer`, sidecar) refusent les autres profils que `upstream_legacy`. `rule_player`,
   `rollout` et `maxi` ne choisissent que dans `legal_plays` (vérifié sur 10 000 donnes) ; leurs
   heuristiques restent celles d'`upstream_legacy`. Sous `upstream_legacy`, rien ne change.
6. **Score de match à 2000 dans les encodages** : normalisation `/2000` des observations
   d'enchères, probabilité de victoire, seaux de score playgen v3, `bid_train_env`. Changer la cible
   n'invalide pas le moteur, mais rend ces modèles hors distribution à 1000.
7. **Enchères heuristiques et `hand_class`** : évaluation par couleur d'atout uniquement
   (`bid/bid_eval/eval_helpers.rs`), `matadors` qui affirme `trump < 4`. Aucun bot ne sait aujourd'hui
   annoncer TA ou SA : il faudra une heuristique nouvelle.
8. **Chargement des poids par taille de fichier** (`bid_net.rs`, `dmc_net.rs`, `belief_net.rs`) :
   les tailles 117/123 et 411 ne sont pas dans les listes connues et passent par un repli. Risque
   de charger un modèle incompatible sans erreur. À remplacer par un manifeste pour tout nouveau format.
9. **Formats CFN et `COLVGM02`** : ni profil, ni annonces, ni TA/SA (CFN n'accepte que `shdc`), ni
   historique d'enchères complet dans CFN. Extension versionnée nécessaire pour les fixtures de bout en bout.
   **X-01** : CFN v2 (`cfn2 …`) enregistre la donne entière — profil et options, retourne, enchères,
   déclarations, cartes — et la rejoue ; la v1 se lit sans changement. `COLVGM02` reste à étendre.

### Ce qui reste réutilisable tel quel

- Cartes en bitset, résolution du pli et légalité couleur (à paramétrer, pas à réécrire).
- `Player` / `AgentSpec` / `game_loop` : bonne frontière pour brancher les bots dans la session.
- IS-DD et IS-MCTS en mondes `uniform`, sur CPU, sans réseau : **le meilleur bot P0** une fois le
  solveur et le score paramétrés par profil.
- L'arène et les specs TOML, à étendre par profil. **AGT-01** : `arena paired --profile`, donnes appariées sous un profil, positions masquées, fautes et latence mesurées ; les specs déclarent leurs profils (`profiles = …`) et aucun modèle n'est accepté hors `upstream_legacy`.
- Le travail documentaire de `docs/rules-survey/` pour justifier les arbitrages.

### Ce qui reste lié à `upstream_legacy`

Tous les modèles publiés (bid v6, DouDou50, belief v4, playgen v2), car ils ont été entraînés sous le
barème historique, « ne pisse pas » et la cible 2000. Ils restent utilisables pour le profil
`upstream_legacy` et comme référence en arène, pas pour les profils maison sans réévaluation.

## 4. Arbitrages

**Mise à jour du 21 décembre 2026 : tous les arbitrages sont résolus.** ARB-10 à ARB-13, issus de
cette analyse, ont été tranchés par le propriétaire. ARB-01 à ARB-09 ont été résolus par la politique
de repli qu'il a fixée (cohérence du règlement maison, puis règle la plus commune de
`docs/rules-survey/`, puis Belote.com). Le détail, la source de chaque décision et les fixtures
S18–S25 sont au §9 de `docs/rules/house-rules.md` (v0.4), qui fait foi.

Conséquences pour le code, par rapport aux sections précédentes :

- **ARB-01** : le « tour fantôme » du partenaire du coincheur (§2.2) disparaît sous les profils maison.
  `upstream_legacy` le garde, ce qui change les séquences d'enchères entre profils.
- **ARB-04** : annonce de belote automatique, donc `play::belote_facts` reste valide pour la recherche.
- **ARB-05** : la prime de capot défense et la belote de la défense entrent dans l'assiette multipliée.
- **ARB-07** : le déclarant d'une générale entame ; la transition enchères → jeu doit fixer le premier
  joueur selon le contrat, et non plus toujours `dealer + 1`. **GEN-01** : fait.
- **ARB-10, ARB-11** : après une générale, ni coinche ni enchère : la phase d'enchères se termine.
  **GEN-01** : fait.
- **ARB-12** : aucun plafond ; le maximum théorique d'une donne reste sous 4 000 points (capot
  surcoinché avec les meilleures annonces et quatre belotes TA : 4 × (162 + 250 + 350 + 80) = 3 368),
  donc `i16` suffit par donne et le cumul de match passe en `i32`.

## 5. Corrections de `docs/audit-technique.md`

Appliquées par T-001 (audit version 2, révision `3360204`) :

- le résumé ne dit plus que `cargo` et `rustc` sont absents ; il reprend la baseline mesurée ;
- `python/colver/web/`, retiré par `244e842`, n'est plus cité comme présent ;
- ajoutés : code d'entraînement absent (§1.1), absence de validation des actions en release
  (§1.2), CI du fork (§1.3, T-002), build sans feature par défaut (§1.4, T-003), corpus
  `upstream_legacy` (T-004), inventaire des tests ignorés (53 à l'exécution, 55 attributs dont
  trois derrière `parallel` ; les 41 tests de recherche et de croyances passent en release) ;
- licences des fiches de modèles : les quatre `docs/hf/*/README.md` déclarent MIT.
