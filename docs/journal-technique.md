# Journal technique

Historique, ticket par ticket, des choix techniques et de la baseline des tests. À consulter
au besoin, et à compléter à la fin de chaque ticket : c'est ici, et non dans `AGENTS.md`, que
s'écrit ce qui change d'un ticket à l'autre.

Les autres historiques ont leur propre fichier :
- règles de jeu et arbitrages : `docs/rules/house-rules.md` §9 ;
- mesures (arène, benchmarks longs) : `docs/measurements/index.jsonl` ;
- écarts entre tes règles et le code : `docs/analyse-ecarts-regles-maison.md`.
- déroulé des tickets (PR, CI, fusions, imprévus) : `docs/journal-pilotage.md`.

## Baseline actuelle

| Commande | Résultat | Depuis |
|---|---|---|
| `cargo test -p colver-core` | 547 passés, 0 échec, 53 ignorés. Les ignorés comprennent un doctest ; plus aucune fixture de tes règles. Corpus compris. | ML-02 |
| `cargo test -p colver-session` | 81 passés, 0 échec | CLA-04 |

## Évolution de la baseline de `colver-core`

| Ticket | Passés | Ignorés |
|---|---|---|
| T-001 (baseline de départ) | 383 | 53 |
| SES-02 | 384 | 53 |
| RUL-01 | 394 | 53 |
| RUL-02 | 404 | 58 |
| RUL-03 | 409 | 58 |
| RUL-04 | 412 | 58 |
| PLY-01 | 414 | 58 |
| BID-01 | 418 | 58 |
| SCO-01 | 423 | 57 |
| SRCH-01 | 431 | 57 |
| AGT-01 | 438 | 57 |
| ACT-01 | 443 | 57 |
| GEN-01 | 448 | 57 |
| GEN-02 | 451 | 56 |
| GEN-03 | 459 | 56 |
| TRU-01 | 462 | 56 |
| TRU-02 | 464 | 56 |
| TRU-03 | 470 | 56 |
| TRU-04 | 473 | 56 |
| TRU-05 | 476 | 56 |
| TRU-07 | 485 | 56 |
| TRU-06 | 491 | 56 |
| ANN-01 | 494 | 56 |
| ANN-02 | 497 | 56 |
| ANN-03 | 501 | 56 |
| ANN-04 | 503 | 55 |
| ANN-05 | 505 | 55 |
| CON-01 | 511 | 54 |
| CLA-01 | 519 | 54 |
| CLA-02 | 523 | 53 |
| CLA-03 | 528 | 53 |
| CLA-04 | 530 | 53 |
| X-01 | 536 | 53 |
| ML-02 | 547 | 53 |

## Choix par ticket

### T-004 · Corpus `upstream_legacy`
- Corpus déterministe `tests/fixtures/legacy_corpus.txt` :
  - 1 000 donnes aléatoires, avec une empreinte de tous les masques légaux ;
  - 300 donnes jouées par des bots heuristiques ;
  - 12 donnes résolues au solveur DD.
- Le hasard vient d'un splitmix64 local, pas de `rand`.
- Régénération uniquement avec `COLVER_REGEN_LEGACY_CORPUS=1`.

### SES-01 à SES-06 · Contrat de session
- Crate `colver-session`, qui dépend du cœur sans ses features par défaut. `serde` n'est ajouté qu'à la session.
- Vocabulaire dimensionné dès le départ pour toutes les variantes : TA/SA, générale, prise classique.
- `src/legacy.rs` est la seule table de conversion vers les indices du moteur en v1.
- La session tient l'historique public des paroles, car le moteur ne garde que la dernière enchère.
- Le snapshot ne recopie pas la mémoire de `GameState` : il rejoue les actions par le chemin validé.
- Bots : ils décident sur une position masquée. En cas d'échec, repli sur l'heuristique, puis sur la première action légale.
- Liaison Python : un adaptateur mince, sans aucune règle en Python ; le GIL est libéré pendant `Bot.decide`.

### RUL-01 · `Ruleset`
- Profils et options validés, avec une politique nommée par domaine de règles.
- Empreinte FNV-1a figée par test ; `Profile::revision` est à incrémenter à chaque changement de politique.
- `RulesetId` tient sur un octet dans `GameState`, à la place de l'octet de remplissage. `upstream_legacy` = 0, donc les octets bruts sont inchangés.
- Snapshot v2, qui porte la configuration et l'empreinte.

### RUL-02 · Politique de score
- Un seul point d'entrée : `DealOutcome` → `score_deal` → `ScoreBreakdown`, dans `engine/scoring.rs`.
- Harnais `tests/score_fixtures.rs`, qui lit S01–S25 dans `house-rules.md`. Une fixture reste `#[ignore]` jusqu'à son ticket.

### RUL-03 · Fin de match
- `match_result` lit la cible du profil.
- Égalité : N-S gagne sous `upstream_legacy` ; sous tes règles, c'est le vainqueur de la dernière donne.
- Vainqueur d'une donne selon ARB-09.

### RUL-04 · Gagnant de chaque pli
- Champ `trick_winners` (`u16`) ajouté à la fin de `GameState` : la taille passe de 84 à 88 octets.
- Un capot réalisé par un seul joueur devient `Sweep::Player` (générale détectée).

### PLY-01 · Légalité de tes règles
- `legal_plays` ne lit la politique que dans les deux branches qui diffèrent : sous-coupe obligatoire, et montée quand on coupe sur son partenaire.

### BID-01 · Enchères de tes règles
- ARB-01 : après une coinche, seuls le preneur et son partenaire répondent.
- Multiplicateurs et valeur du capot portés par `BiddingPolicy`.

### SCO-01 · Score de la coinche
- `ScoringPolicy::Coinche` (§7.1, ARB-05).
- Capot et générale spontanés sont détectés sans changer le contrat.

### SRCH-01 · Recherche sous tes règles
- `play::play_deduction` : déduction publique exacte. Sous tes règles, qui défausse sans sous-couper révèle qu'il n'a plus d'atout.
- Les croyances appellent cette déduction sous tes règles ; `upstream_legacy` garde ses copies.
- Les sources de mondes playgen sont refusées hors `upstream_legacy`.
- Le solveur prend ses constantes dans le moteur.

### AGT-01 · Arène appariée
- `arena::run_paired` :
  - positions masquées à chaque appel ;
  - fautes comptées, puis remplacées par un coup légal ;
  - résultats indépendants du nombre de fils.
- `Ruleset::for_evaluation` accepte, pour l'évaluation seulement, les profils encore fermés à `Ruleset::new`.
- `AgentSpec.profiles` déclare les profils couverts par un bot.

### ACT-01 · Schéma d'actions d'enchères v2
- `engine/bid_schema.rs` : 69 actions, masque `BidMask` (`u128`).
  - Indices 0–42 identiques au v1.
  - Points TA en 43–51, points SA en 52–60, capots TA/SA en 61–62.
  - Générales en 63–68.
- Masque légal = état ∩ profil (`BidMask::for_rules`) ∩ moteur (`ENGINE_SUPPORTED`). Le moteur n'accepte que le v1 jusqu'à TRU-01 et GEN-01.
- La classique a un masque vide ; sa prise aura son propre espace (CLA-01).
- Les modèles, les observations et `GameState::legal_actions` restent en v1.
- `colver-session` passe par le masque v2.
- Table complète : `colver-session/schema/README.md`.
- Coût mesuré : 3,8 ns par appel, contre 3,7 ns pour `legal_bids`.

### GEN-01 · Contrat générale et enchères
- Pas de nouveau champ dans `GameState` (88 octets) :
  - la générale est codée 50 dans `Contract::value` (`bidding::GENERALE_VALUE`, C = 500), comme 25 pour le capot ;
  - son déclarant est `last_bidder`, déjà lu comme preneur par le score.
- `bidding::generale_open` : comme une surenchère, en phase d'enchères, sans coinche en cours (ARB-01) et au-dessus de tout contrat, capot compris.
- `bidding::apply_generale` : la générale clôt les enchères (ARB-11), sans coinche (ARB-10), et le déclarant entame (ARB-07).
- La générale n'existe qu'au schéma v2 :
  - `bid_schema::apply_bid` vérifie le masque, puis applique ; une action refusée renvoie `IllegalBid` sans rien changer ;
  - `ENGINE_SUPPORTED` contient maintenant les générales à une couleur (63–66) ; à TA et SA (67–68), elles attendent TRU-01 ;
  - `GameState::step` et `legal_actions` restent en v1 : les agents actuels n'annoncent jamais de générale.
- Objectif : `DealOutcome::generale_made`, vrai si le déclarant fait seul les huit plis. Le score reste refusé jusqu'à GEN-02, la recherche jusqu'à GEN-03.
- Session :
  - les enchères s'appliquent par `apply_bid`, et le contrat du moteur se convertit en `Contract::Generale` ;
  - les bots avancent leur état sur une générale (qu'ils n'observent pas, faute d'indice v1) ;
  - leur état rejoué prend maintenant les règles du match. Avant, il retombait sur `upstream_legacy`, un défaut sans effet tant que tes profils restent fermés.
- `Match::start(Ruleset, seed)` en `pub(crate)` : les tests de la session ouvrent un match sous tes règles par `Ruleset::for_evaluation`.
- Coût mesuré du masque v2 : 5,1 ns par appel, contre 3,8 ns pour `legal_bids`. Rollouts inchangés.

### GEN-02 · Score de la générale
- `coinche_generale_score`, appelée par `coinche_score` pour une générale (ARB-07) :
  - réussie, T = 162 + 500 + A_T + B_T et D = A_D + B_D (formule ordinaire du §7.1 avec M = 1, la défense n'ayant aucun pli) ;
  - chutée, T = B_T et D = 162 + 500 + A_D + B_D.
- Pas de prime de capot pour la défense sur une générale chutée (« aucune autre prime », ARB-07).
- Une générale coinchée est refusée (`Unsupported`, ARB-10).
- Fixtures S18 et S19 actives.
- Le test de SCO-01 qui exigeait le refus de la générale « jusqu'à GEN-02 » exige maintenant le refus de la générale coinchée.
- La générale en contrée (prime de 350, ARB-06) viendra avec CON-01 (fait, voir plus bas).
- La recherche lit encore une générale comme chutée : `from_ns_card_points` n'a pas les plis par joueur. À reprendre en GEN-03.

### GEN-03 · Objectif de recherche pour la générale
- Recherche à part, `search/generale.rs`, plutôt qu'une extension du solveur en points.
  - La générale est un objectif booléen ; le solveur maximise des points par camp.
  - Le solveur en points reste intact, donc `upstream_legacy` aussi.
  - Le camp du déclarant cherche un coup gardant tous les plis au déclarant : le partenaire coopère, dans les limites de la légalité.
  - La défense cherche un pli. Le premier pli perdu arrête la branche.
  - Les débuts de pli sont mémorisés par les quatre mains : tant que la générale tient, c'est le déclarant qui entame.
- API :
  - `declarer_takes_all` dit si le déclarant fait seul tous les plis ;
  - `generale_root_scores` le dit pour chaque coup légal.
- Coût mesuré en release, par position de départ, tous les coups de la racine compris :
  - mains aléatoires : 42 µs en moyenne, 5 ms au pire ;
  - mains fortes (quatre atouts maîtres et trois as) : 3,4 ms en moyenne, 34 ms au pire.
- IS-DD : `solve_world` aiguille un monde en générale vers cette recherche.
  - Le résultat est rendu dans l'échelle du solveur, 252 points au camp du déclarant si la générale passe, 0 sinon.
  - `world_value` le relit en réussite ou chute, puis le marque par `scoring::generale_score_delta_with_belote`.
  - Ces points ne sont pas ceux du monde ; ils ne servent qu'à départager.
- Enchères : les bots n'annoncent jamais de générale, car leurs stratégies décident au schéma v1. C'est documenté dans `docs/agents.md`. Les humains l'annoncent par la session.
- Un bot qui annonce la générale demandera deux choses absentes aujourd'hui : un enchérisseur au schéma v2, et un seuil d'évaluation sur les mondes échantillonnés.

### TRU-01 · Modes d'atout : valeurs, forces, gagnant du pli
- `ContractType::{AllTrump, NoTrump}`, et `Contract::trump` vaut `TRUMP_ALL` (4) ou `TRUMP_NONE` (5). `GameState` est inchangé.
- Tables de valeurs `ALL_TRUMP_POINTS` et `NO_TRUMP_POINTS`, chacune à 38 points par couleur, soit 152.
- `trick_winner` : en TA/SA, seule la couleur demandée gagne, à l'ordre de l'atout en TA et à l'ordre ordinaire en SA. Le chemin de l'atout couleur reste intact.
- Un contrat TA/SA n'est atteignable qu'avec TRU-04. D'ici là, la légalité (`trump_suit`), la belote, le solveur et les heuristiques supposent `trump < 4`.
- Les donnes du test aléatoire se jouent pli par pli, faute de légalité TA/SA avant TRU-02.
- Benchmark : pas de régression (rollouts entre 799 et 806 ns).

### TRU-02 · Légalité TA/SA
- `legal_plays_all_or_no_trump`, choisie par le mode du contrat (`trump` ≥ 4) :
  - en TA, monter dans la couleur demandée si possible, partenaire compris, avec les fonctions de l'atout appliquées à cette couleur ;
  - en SA, fournir simplement ;
  - sinon, défausse libre dans les deux modes.
- `play_deduction` en TA/SA ne rend que le vide de la couleur demandée. Le plafond « rien de plus fort dans cette couleur » en TA n'est pas rendu : `trump_ceiling` ne vaut que pour l'atout couleur, et les croyances qui le lisent attendent TRU-05.
- `check_belote` ne compte rien en TA/SA. C'est la règle en SA ; les belotes de TA (une par couleur) viennent avec TRU-03.
- Benchmark inchangé (rollouts autour de 800 ns).

### TRU-03 · Belotes en TA et SA
- Nouveau champ `GameState::all_trump_belotes` (`u16`) : 4 bits par couleur, soit le statut (0 rien, 1 belote, 2 rebelote) et le siège. Il occupe les deux octets de remplissage de fin (décalage 86) : `GameState` reste à 88 octets, aucun champ ne bouge, et l'état `upstream_legacy` est inchangé.
- Le champ n'est lu qu'en TA, via `GameState::belote_in_suit(suit)`. Un état ancien relu par `set_state_bytes`, où ces octets de remplissage n'étaient pas garantis nuls, n'est donc pas affecté.
- À l'atout couleur, le score, la vue et les événements de session continuent de lire `belote`/`belote_player` par camp, à l'identique. Raison : des états fabriqués à la main (tests de score) posent `belote[team]` sans `belote_player`, et une lecture par couleur les aurait changés.
- `check_belote` : en TA, chaque couleur pour elle-même ; en SA, rien.
- `belote_bonus` et `final_belote` : 20 par couleur en TA, jusqu'à 80 pour un camp ; 0 en SA.
- `belote_facts` : la logique d'une paire (annonce, silence) est factorisée dans `pair_facts`. Elle est appelée sur la paire d'atout (lecture par camp, comme avant), sur chacune des quatre couleurs en TA, et pas du tout en SA. Un test aléatoire vérifie qu'en TA les déductions ne contredisent jamais les vraies mains.
- Session : en TA, un événement `Belote` par couleur, et `PlayerView::belotes` liste jusqu'à quatre lignes. Le schéma ne change pas : la couleur se lit sur la carte jouée juste avant (`PlayerActed`).
- Benchmark mesuré en alternance avec le commit précédent, sur la même machine (trois passes chacun, ns par rollout) : avant 836–967 / 1264–1363 / 1379–1431 / 1248–1391, après 816–1264 / 1276–1369 / 1342–1430 / 1195–1325. Pas de régression mesurable. La machine était plus lente que lors de TRU-02 : ces chiffres ne se comparent pas aux 800 ns de TRU-02.

### TRU-04 · Enchères TA/SA
- `ENGINE_SUPPORTED` couvre les 69 actions. Le masque d'état des enchères TA/SA se déduit du masque v1 : un montant TA/SA est permis quand le même montant l'est à pique, et le capot TA/SA quand le capot à pique l'est. C'est la règle « même montant interdit quel que soit le mode » de BID-01.
- `bid_schema::apply_bid` applique les points et capots TA/SA par `bidding::apply_all_or_no_trump_bid`, et les générales TA/SA par `apply_generale`, élargie à `trump` 4 et 5. Le chemin v1 partage maintenant `raise` (les mêmes cinq affectations qu'avant), sans changement de comportement. `last_bid_suit` peut valoir 4 ou 5.
- Session : `contract_from_engine` passe par le schéma v2 et rend aussi les contrats TA/SA (auparavant `None`).
- Bots de la session : les enchérisseurs du moteur lisent `last_bid_suit` comme une couleur. `Suit::from_u8(4)` est un `transmute` protégé seulement par un `debug_assert`, donc un comportement indéfini en release. Le jeu de la carte suppose aussi un atout couleur. Dans une position dont l'enchère la plus haute ou le contrat est TA/SA, `Bot::decide` ne consulte donc pas ses joueurs : il passe, puis joue sa première carte légale (`FirstLegal(NoPrimary)`), et les joueurs n'observent rien de ces positions. TRU-05 et TRU-06 lèveront cette restriction.
- Tests existants mis à jour (les miens, pas ceux d'upstream) : ouverture et après-capot de `generale_is_offered_only_when_the_profile_has_it`, `refused_bids_change_nothing`, l'oracle de `random_deals_with_the_v2_mask` et le test session `generale_is_offered_and_played_under_house_rules`. Ils supposaient TA/SA absents du masque.
- CFN n'accepte toujours que `shdc` : écrire en CFN une position TA/SA panique (index hors bornes), comme avant ce ticket pour un contrat TA/SA construit à la main.
- Benchmark mesuré en alternance avec TRU-03 (trois passes chacun) : rollouts inchangés (782–814 / 1232–1236 / 1291–1317 / 1115–1134 ns, contre 810–811 / 1240–1241 / 1291–1299 / 1113–1122). `legal_bid_mask` passe de 4,3–4,8 à 5,3–5,4 ns par appel, à cause de la boucle TA/SA ; `legal_bids` v1 est inchangé (3,2–3,6 ns).

### TRU-05 · Solveur et recherche en TA/SA
- Le solveur joue les coups par `apply_play` et `legal_plays`, déjà justes en TA/SA (TRU-01 à TRU-03). Les bornes d'élagage (162 points, dix de der, capot) ne dépendent pas du mode. Le seul défaut était la réduction des cartes équivalentes : en TA, elle appliquait la règle ordinaire (par exemple 9 et 8 fusionnés, alors que le 9 vaut 9 points en TA), ce qui faussait les valeurs. Désormais, en TA, chaque couleur prend la règle de l'atout (seule égalité {7, 8}, adjacents) ; en SA, la règle ordinaire (mêmes égalités {7, 8, 9} et même ordre). Les boucles de référence prennent maintenant la table de points en paramètre, et un test exhaustif (toutes les entrées) prouve les deux règles sur `ALL_TRUMP_POINTS` et `NO_TRUMP_POINTS`.
- Acceptation : `solve`, `solve_reuse_tt`, chaque carte de `solve_with_scores` et `solve_best_card` égalent la force brute sur 800 fins de donne TA/SA de 8 à 12 cartes. Avant le correctif, le test échouait en TA (62 au lieu de 71).
- Ordre des coups : en TA, juger le maître du pli à l'ordre de l'atout dans la couleur demandée a été essayé et mesuré, puis retiré : 485 064 nœuds par donne contre 479 821 sans (+1 %). L'ordre des coups ne change que la vitesse, jamais la valeur.
- Symétries de couleurs : `suit_perm.rs` ne sert qu'à l'augmentation de données ML (observations d'enchères, playgen), pas à la recherche. Rien à changer pour TRU-05.
- IS-DD à mondes uniformes (le bot P0 de tes règles) : mode-agnostique hors solveur, déterminisation et score. Test : 40 donnes TA/SA jouées par quatre joueurs IS-DD, sans coup illégal. La recherche de la générale (GEN-03) est conforme à la recherche simple en TA et en SA (test étendu aux trois modes).
- Non couverts, car hors « solveur et recherche » : le joueur heuristique (`rule_player`), les politiques de rollout (`rollout.rs`) et les croyances (`card_beliefs`, `belief_state`), qui lisent `trump_suit()` ou `last_bid_suit` comme une couleur, ainsi que le plafond de TA dans `play_deduction`, qui ne sert qu'aux croyances. Le garde-fou TA/SA des bots de la session reste donc en place.
- `dd_bench [donnes] modes` résout aussi chaque donne à TA et SA, et donne le nombre de nœuds par mode avec `--features solver_stats`. 300 donnes complètes : 406 137 nœuds à l'atout couleur, 485 064 en TA (×1,19), 920 759 en SA (×2,27) ; en temps moyen, 7,7 / 9,4 / 17,5 ms. Le SA coûte plus, faute de coupe qui force le jeu. Perte acceptée par le ticket.
- Benchmark général inchangé (794 / 1213 / 1268 / 1113 ns par rollout) ; l'atout couleur garde exactement le même chemin dans le solveur.

### TRU-07 · Joueurs heuristiques et croyances en TA/SA
- Un seul joueur TA/SA à information cachée, `rule_player::all_or_no_trump_play_action`, sert de branche TA/SA à `rule_play_action`, `rollout::heuristic_play_action` et `maxi::maxi_play_action`. Leur logique couleur reste intacte, et `upstream_legacy` n'a pas de contrat TA/SA. La règle : une carte est maîtresse si aucune carte cachée de sa couleur ne la bat (ordre de l'atout en TA, naturel en SA). À l'entame, encaisser une maîtresse (d'abord là où il reste des cartes à prendre, puis la plus riche), sinon jouer la plus faible carte de la couleur la plus longue. En fournissant, charger un partenaire maître sûr ; sinon prendre avec la plus faible carte gagnante sûre (ou gagnante en dernier joueur), sinon céder la moins chère. En défausse, garder ses maîtresses. Ce sont des choix de bot, pas des règles. Le rollout et maxi voient toutes les mains mais n'en lisent ici que la leur : c'est assez pour un rollout, et c'est plus simple qu'une seconde politique. Contre « première carte légale », en donnes appariées, le camp heuristique fait 67,6 % des points en TA et 62,7 % en SA.
- `play_deduction` gagne `lead_ceiling`. En TA, fournir sous la plus forte carte de la couleur demandée prouve « rien de plus fort dans cette couleur », puisqu'il fallait monter, partenaire compris. En SA, rien. Le champ est séparé de `trump_ceiling` (atout couleur) pour qu'un consommateur ancien ne l'applique pas à `contract.trump` = 4. `apply_play` n'en tient pas compte : `voids` ne code que des vides.
- `CardBeliefs` et `BeliefState` prennent en TA/SA les faits du moteur (`play_deduction`, vides et plafond), quelle que soit la légalité. Ils sautent les inférences douces, écrites pour l'atout couleur (« entame de l'as, donc le 10 et le roi », coupes), et ne lisent plus une coinche (ni, pour `BeliefState`, une passe) sur une enchère TA/SA comme une couleur : c'était un `Suit::from_u8(4)`, indéfini en release. Les mondes pondérés de l'IS-DD respectent donc le plafond TA. Test : 3 000 donnes TA/SA, plus de 1 000 plafonds hors observateur, aucune carte réelle exclue, chaque monde pondéré rejouable. Sans le plafond, le test échoue.
- `partner_is_master` reste réservé à l'atout couleur. Une branche TA/SA y coûtait jusqu'à 5 % sur les rollouts aléatoires, dans le bruit de mesure : le joueur TA/SA appelle `play::lead_suit_leader`.
- Écart avec le texte du ticket : `game_replay::TrumpCeilingTracker` ne suit pas le plafond TA. Il ne garde qu'un masque d'atout par joueur, et ne nourrit que les contraintes d'entraînement de playgen, refusé sous tes règles. Il ne fait aucune lecture indéfinie en TA : sa branche couleur n'est atteinte que sous `upstream_legacy`.
- Session : `Bot::decide` ne garde le garde-fou que pour les enchères (enchère TA/SA la plus haute → passe, TRU-06). Le jeu d'un contrat TA/SA va au joueur principal, qui l'observe. Une spec avec un modèle ou des mondes playgen (`AgentSpec::check_all_or_no_trump`, mêmes conditions que `check_profile` hors `upstream_legacy`) n'est pas consultée dans ce cas : le secours heuristique joue, raison `no_primary`. Un joueur fourni par l'hôte (`with_player`) reste consulté. Test : les specs heuristique, règles, IS-DD uniforme et smart-ISMCTS jouent une donne TA et une donne SA, source `primary`.
- Benchmark : 5 passes alternées base/branche, 788/782, 1222/1260, 1281/1292, 1106/1103 ns par rollout. C'est dans le bruit de la machine, sauf peut-être la donne complète aléatoire (+3 %), dont le chemin couleur n'a pas changé.

### TRU-06 · Heuristique d'enchères TA/SA
- Protocole : les joueurs décident et observent les enchères au schéma v2 (69 actions, les 43 premières identiques au v1). `BidFunction::bid` répond en v2 ; l'ancien corps devient `BidFunction::colour_bid` (v1). `bid_schema::step_v2` applique une action, enchère vérifiée contre `legal_bid_mask`, carte comme `step`. Il sert à `game_loop` (enchère illégale → `AgentError::Unsupported`), à `arena::play_deal_hidden` (masque v2 en 128 bits) et à la session (`from_engine` et `engine_index` en v2). `GameState::step` et `legal_actions` restent au v1 : les rollouts et l'entraînement n'en voient rien. Sous `upstream_legacy`, le masque v2 est le masque v1, et une enchère légale s'applique exactement comme par `step`. Le corpus passe sans régénération.
- Couche TA/SA unique devant les enchérisseurs couleur : `bid_eval::all_or_no_trump::with_all_or_no_trump`, plutôt qu'une modification de chacun des six. Sous un profil sans TA/SA, elle rend la réponse couleur bit pour bit (test sur 1 500 enchères aléatoires, `upstream_legacy` et `house_coinche` couleur seule). Quand la plus haute enchère est TA/SA, l'enchérisseur couleur n'est jamais consulté, puisqu'il lit `last_bid_suit` comme une couleur ; `answer_all_or_no_trump` décide. Sinon, TA/SA est annoncé quand il vaut au moins l'enchère couleur. À égalité, c'est TA/SA : l'égalité vient souvent du plafond à 120 (exemple : maxi annonçait 120 cœur avec V9 secs et quatre valets). Pas de changement de mode sur son partenaire. Coinche, surcoinche et capot proposés par l'enchérisseur couleur sont suivis tels quels.
- Évaluation : `evaluate_all_trump` compte les maîtresses (V 7, 9 avec le V 5, A derrière V9 3, 10 derrière V9A 2) et la longueur derrière un valet ; `evaluate_no_trump` fait de même avec as et dix, la longueur comptant double derrière un as. Seuils calibrés par `bin/all_no_calibrate.rs` (3 000 donnes, graine 1, 202 s) : la tranche couleur de chaque montant réussit à 57–67 % au double-dummy (« DD ≥ montant »), et chaque seuil TA/SA est le plus petit score dont la tranche atteint ce taux, arrondi vers le prudent. TA : 80 dès 14, 90 dès 19, 100 dès 23, 110 dès 27, 120 dès 33. SA : 80 dès 12, 90 dès 16, 100 dès 20, 110 dès 25, 120 dès 29. Pas de 130, faute de mains pour le mesurer. Ce sont des choix de bot, pas des règles.
- Réponses à une enchère TA/SA : partenaire → +10 avec une maîtresse du mode (valet en TA, as en SA), jusqu'à 120, sinon passe ; adversaire → coinche avec deux maîtresses du mode, sinon surenchère dans le meilleur mode de sa main (TA, SA ou couleur par `evaluate_for_trump`) s'il vaut plus, sinon passe. La générale reste hors des bots.
- Croyances : une enchère v2 hors v1 (TA, SA, générale) n'apprend rien à `CardBeliefs` ni à `BeliefState`. Elle aurait été décodée de travers par `decode_bid`.
- Session : plus de garde-fou d'enchères. Une spec à modèle ou à mondes playgen n'est pas consultée dans un match dont les enchères dépassent le v1 (TA, SA ou générale), de la première enchère à la dernière carte, puisqu'elle observerait des indices v2. Avant TRU-06, une générale n'était pas observée ; elle l'est maintenant.
- Arène : `arena paired … --all-no` joue `house_*` avec TA/SA. `BotStats::by_mode` et le résumé donnent les contrats et leur réussite par mode. Mesure (1 000 donnes appariées, graine 2026, P0 IS-DD contre secours heuristique, mêmes enchérisseurs) : sur 1 000 contrats, 846 à la couleur, 69 en TA (7 %), 85 en SA (8,5 %). P0 réussit 70,7 % en couleur, 73,9 % en TA, 64,7 % en SA ; le secours 50,0 / 43,5 / 37,6 %. Aucune faute. Consignée dans `docs/measurements/index.jsonl`.
- Benchmark non relancé : ni `GameState`, ni `play`, ni la recherche n'ont changé, et les rollouts appellent toujours `heuristic_bid` (v1) directement.

### ANN-01 · Détection des combinaisons
- `engine/announce.rs`, fonctions pures. `combinations(hand)` rend les suites maximales de chaque couleur dans l'ordre naturel (7 8 9 10 V D R A : le 10 est entre le 9 et le valet, contrairement à l'ordre de force), puis les carrés de 9 à A. Les carrés de 7 et de 8 sont interdits, donc jamais détectés. Chevauchements permis : une carte peut servir à un carré et à une suite.
- Une suite se lit sur toute sa longueur (sept cartes consécutives = une suite de 7, qui vaut cent). Lecture retenue de « détecter toutes les combinaisons » (§5) : une sous-suite ne bat jamais la suite qui la contient, et chaque joueur n'annonce que sa meilleure combinaison (ARB-03). Le résultat ne change donc pas, et aucune règle n'est ajoutée au §9.
- `Combination::points(trump)` porte le barème : tierce 20, cinquante 50, cent (5 à 8) 100. Carrés selon ARB-02 : V 200, 9 150, A/10/R/D 100 à l'atout couleur et en TA ; A 200, 10 150, R/D/V/9 100 en SA. `Combination::cards()` rend les cartes, pour la déterminisation d'ANN-05.
- Pas d'allocation : `Combinations` tient dans un tableau de quatre (au plus deux suites et deux carrés dans huit cartes), pour servir plus tard dans la recherche.
- Tests : cas du règlement ; carré et suite qui partagent une carte ; 200 000 mains comparées à une référence naïve (toutes les suites de 3 à 8 non prolongeables), dont la moitié tirée dans deux couleurs seulement pour multiplier les suites longues.

### ANN-02 · Comparaison et attribution
- `Combination::compare(other, trump)` compare une clé de force : valeur, puis carré avant suite (le cas ne se pose qu'à 100), puis hauteur, puis suite d'atout à l'atout couleur. La hauteur d'un carré est son rang hors atout : le rang moteur est déjà dans l'ordre 9 < V < D < R < 10 < A. Celle d'une suite est sa plus haute carte dans l'ordre naturel. La longueur ne départage pas ; en TA et SA, aucune couleur n'a la priorité. `Equal` ne se produit qu'entre deux suites de même valeur et même hauteur, aucune d'atout.
- `best(hand, trump)` donne l'annonce d'un joueur (ARB-03). `attribute(declared, trump)` donne les annonces retenues par siège et les points par camp. Un camp strictement meilleur valide toutes ses annonces ; à égalité des meilleures, seules les annonces de force maximale sont retenues, dans les deux camps.
- Règle ajoutée par la politique de repli, **ARB-14** (§9) : entre carrés de même valeur, l'ordre hors atout A > 10 > R > D > V > 9. En SA, cela donne R > D > V > 9 pour les carrés à 100. Le §5 n'écrivait que « A > 10 > R > D », c'est-à-dire l'ordre de la couleur, et aucune source ne traite le SA. À valider par le propriétaire.
- Tests : les trois tests complémentaires du §8 (tierces égales, deux cents égaux et tierce perdue, suites longue et courte), le camp strictement meilleur, la hiérarchie complète (dont ARB-14) et la meilleure annonce d'une main. Une erreur dans mon propre attendu a été corrigée en écrivant le test : en SA, un carré de 9 vaut 100 et bat un cent.

### ANN-03 · Phase de déclaration
- **État** : `GameState::declarations`, un octet par siège, ajouté à la fin (décalage 88). La taille passe de 88 à 92 octets, sous le plafond de 96, et aucun champ ne bouge. Le test de disposition `test_ruleset_id_takes_the_old_padding_byte` attend désormais 92 octets et le nouveau décalage : c'est le seul attendu existant modifié dans le moteur. Codage : 0 en attente, 1 « pas d'annonce », 2–7 carré, 8–199 suite, `0xF0` + nature.
- **Action de jeu** : `NO_ANNOUNCEMENT` (32), ou `ANNOUNCE + k` (33–36) pour la `k`-ième combinaison de `combinations(main)`. Le masque (`declaration_mask`, `declarable`) contient toujours « pas d'annonce » et chaque combinaison de même force que la meilleure (ARB-03). `bid_schema::step_v2` exige la déclaration avant la première carte du joueur ; son erreur devient `IllegalAction` (enchère, déclaration, ou action qui n'est pas une carte). Les fonctions bas niveau (`apply_play`, `GameState::step`) ignorent la déclaration : solveur, rollouts et IS-DD jouent les cartes sans changement.
- **Chaque siège déclare**, même sans combinaison : son seul choix est alors « pas d'annonce ». Sinon, celui qui aurait le choix se trahirait en renonçant. Ne rien avoir et renoncer se disent pareil (ARB-15).
- **Résolution** dans `resolve_trick`, à la fin du premier pli, si au moins un siège a déclaré (un test `[u8; 4] != [0; 4]`) :
  - une déclaration jamais faite devient « pas d'annonce » ;
  - une annonce non retenue est réduite à sa nature.

  Après le premier pli, l'état ne contient donc plus que de l'information publique. `retained_announcements()` donne le A du barème, pour ANN-04.
- **Information cachée** : `masked_view` réduit à leur nature les annonces non résolues des autres sièges (`mask_declarations`). Une recherche qui simule le premier pli depuis une vue masquée laisse ces natures hors de la comparaison. ANN-05 devra leur donner une combinaison compatible avant de simuler.
- **Boucles** : `game_loop` et l'arène font elles-mêmes la déclaration, par `default_declaration` (meilleure annonce, la première des ex æquo), sans consulter ni informer les joueurs, qui ne savent pas encore lire ces actions. Les bots de la session font de même : nouvelle source de décision `DecisionSource::Rule`, « rule » en Python. C'est la politique de départ que prévoit ANN-05. Le score ignore encore les annonces (ANN-04) : les résultats d'arène ne changent pas.
- **Session** :
  - actions `announce` (suite : couleur, longueur, plus haute carte ; carré : rang) et `no_announcement`. `Rank` se sérialise par son code de carte ;
  - événements privés : `announcement_proposed` à la clôture des enchères, et `player_acted` d'une déclaration ;
  - événements publics : `announcement_declared`, qui ne donne que la nature, et `announcements_resolved`, qui montre les seules annonces retenues après le premier pli ;
  - vue : `announcements`. Le siège y voit sa propre annonce en entier, prise dans ses actions, même perdue ;
  - le filtre des paroles (`bids`) ne garde plus que les enchères, pour ne pas montrer une déclaration ;
  - tout est additif dans le schéma v1 (§ Versionnage du README).
- **Tests adaptés** sans changer d'attendu. Sous `house_coinche`, les annonces sont activées par défaut et chaque siège déclare désormais au premier pli. Quatre tests de bots excluent donc ces déclarations des décisions qu'ils attribuent au joueur principal. Le test des belotes TA joue jusqu'à la fin de la donne au lieu de 32 actions. T13 tourne aussi sous `house_coinche`, sur 16 graines, parce que les matchs y finissent plus vite.
- **Correctif annexe** (commit séparé) : en générale, la vue de session reconstruisait les plis terminés depuis le joueur après le donneur, au lieu du déclarant (ARB-07). Meneur et gagnant étaient faux. `GameState::first_trick_leader` porte désormais la règle, partagée par les enchères et la vue. `cfn.rs` fait la même hypothèse, à reprendre avec X-01.
- **Benchmark**, en alternance avec l'état sans le champ (trois passes chacun, ns par rollout) :
  - rollouts sur une donne fixe inchangés : 794–811 avant, 790–845 après ;
  - donnes complètes environ +3 % : 1221–1227 / 1275–1276 / 1092–1104 avant, contre 1260–1261 / 1310–1311 / 1122–1150 après ;
  - `legal_bid_mask` inchangé.

  L'écart vient vraisemblablement de la copie de 92 octets au lieu de 88 et de l'initialisation. Il est accepté : le champ tient dans le budget.

### ANN-04 · Score avec annonces
- Les formules du §7.1 avec A_T et A_D existaient depuis SCO-01. Les fixtures S03, S04, S07 et S21 passaient donc déjà au niveau de `score_deal` ; leur test n'est plus ignoré.
- Ce qui manquait : `DealOutcome::from_state` mettait les annonces à 0. Il lit désormais `GameState::retained_announcements()`. Le score d'une donne jouée passe par là : `deal_breakdown`, `deal_score`, la boucle de match, l'arène et la session.
- Le barème lui-même ne bouge pas. Les annonces du preneur sont perdues en chute (T = B_T), et celles de la défense quand le preneur réussit un contrat coinché (ARB-05 a).
- Test sur 3 000 donnes jouées avec déclarations, dans les six modes, à divers montants et niveaux de coinche :
  - le résultat lu dans l'état porte les annonces retenues ;
  - le score égale `score_deal` de ce résultat ;
  - chute : rien pour les annonces du preneur ;
  - réussite coinchée : rien pour celles de la défense.

  La donne scriptée d'ANN-03, jouée jusqu'au bout dans la session, marque bien ses 220 points d'annonces si Nord-Sud réussit.
- Hors périmètre, pour ANN-05 : `DealOutcome::from_ns_card_points`, c'est-à-dire le score des mondes de la recherche (IS-DD, généralement), ignore encore les annonces. Les bots ne jouent donc pas encore en fonction d'elles.

### ANN-05 · Annonces, bots et recherche
- **Déclaration des bots** : la politique déterministe du ticket, la meilleure annonce (`default_declaration`), est en place depuis ANN-03 dans la boucle de match, l'arène et la session. Les joueurs ne décident pas encore eux-mêmes, et ne reçoivent pas les actions de déclaration dans `observe`. Ce qui est public leur arrive par l'état (`masked_view`) et par les faits ci-dessous.
- **Déterminisation** : `announce::revealed_facts` ajoute aux faits de la belote (`play::belote_facts`) les cartes encore en main de chaque annonce retenue. Ces cartes sont détenues par l'auteur de l'annonce (`held`) et interdites aux autres (`banned`). Tout ce qui lit ces faits les respecte donc :
  - les trois déterminisations (`ForcedCards`), donc la source uniforme ;
  - le filtre des mondes playgen (`retain_valid`) ;
  - les croyances (`apply_belote_facts`).

  Le désactivateur d'ablation (`COLVER_NO_BELOTE_FACTS`) coupe aussi ces faits.
- **Contraintes non prises en compte**, faute de les exprimer en cartes : les natures, celles d'avant la résolution et celles des annonces perdues (« ce siège avait une tierce »), et « pas d'annonce ». Elles ne contraignent pas les mondes.
- **Score des mondes** : `announce::world_announcements(world)` entre dans `DealOutcome::from_ns_card_points` et dans le score de générale d'IS-DD.
  - Après la résolution : les annonces retenues.
  - Pendant le premier pli : l'attribution des déclarations du monde. Qui n'a pas déclaré annonce sa meilleure combinaison, comme les bots. Une nature seule prend la meilleure combinaison de cette nature dans la main du monde, à défaut la plus faible possible (`weakest` : suite basse hors atout, carré de dame, ou de 9 en SA).
  - Les enchères des bots n'en tiennent pas compte : l'évaluation ne passe pas par ce chemin.
- **Arène** : `arena paired` accepte `--announcements`. Mesure (`docs/measurements/index.jsonl`, 1 000 donnes appariées, graine 2026, `house_coinche` avec annonces) : P0 devance le secours de +46,6 points par donne, IC 95 % [39,8 ; 53,4], 0 faute ; contrats réussis 79,9 % contre 62,6 %. Témoin sans les annonces dans la recherche, même graine : +43,1 [36,1 ; 50,1]. L'écart va dans le bon sens mais reste dans le bruit.
- **Benchmark**, en alternance avec ANN-03 (deux passes chacun, ns par rollout) : 835–848 / 1281–1318 / 1343–1358 / 1172–1178, contre 847 / 1323–1329 / 1353–1369 / 1184–1218. Pas de régression.
- **Tests** : mondes tirés après la révélation d'un carré et d'une suite (trois déterminisations, source uniforme, rejet par `retain_valid`) ; score des mondes résolu, pendant le premier pli, avec une nature sans combinaison, et hors profil.

### CON-01 · Profil `house_contree`
- `contree_score` dans `engine/scoring.rs`, à côté de `coinche_score` ; `score_deal` ne refuse plus que la classique.
- Points de plis du preneur augmentés de la prime du dernier pli (ARB-06) quand son camp fait les huit plis, annoncés ou non : +90 (252) sur un capot, +340 (502) sur une générale, c'est-à-dire huit plis d'un même joueur du camp, partenaire compris. Jamais de prime pour la défense, qui marque 162 fixe en chute.
- Réussite : `P_T + B_T ≥ C` sauf litige 81/81 ; capot (260) : les huit plis au camp ; générale : les huit plis au seul déclarant.
- Contrat ajouté seulement contré ou surcontré (`M × C`, M = 2 ou 4), en réussite comme en chute. Sans contre : réussite `T = P_T + B_T`, `D = P_D + B_D` ; chute `T = B_T`, `D = 162 + B_D` (S24).
- Générale annoncée : aucune règle ne la chiffrait en contrée. ARB-16, par la politique de repli : formules d'ARB-06 avec M = 1 (elle ne se contre pas, ARB-10), donc 502 + B_T réussie, 162 + B_D chutée. Conséquence à valider : sans contre, un capot ou une générale annoncés rapportent autant que réalisés sur un contrat à 80.
- Refusés (`Unsupported`) : annonces, capot à 250, générale contrée, prise classique.
- Le profil reste fermé : `Profile::implemented` ne change pas, `Ruleset::new` refuse toujours `house_contree`.
- Recherche : les feuilles d'IS-DD passent par le barème du profil. Approximation connue : `from_ns_card_points` ne voit qu'un capot d'équipe (pas les plis par joueur), donc une générale non annoncée y vaut 252 au lieu de 502. Sans effet sur le score réel.
- Tests : fixtures S14, S22–S25 actives ; formules et refus en test unitaire ; propriété (aucun score négatif, `made` ⇔ T > B_T) sur plus de 20 000 combinaisons ; 3 000 donnes jouées et marquées, et un joueur IS-DD sur 20 donnes (`house_search`).

### CLA-01 · Donne partielle et prise en deux tours
- Nouveau module `engine/classic.rs`. Le moteur n'a qu'une phase de plus, `Phase::Taking` (valeur 3), entre la donne et le jeu ; enchères et jeu ne changent pas.
- **Actions de prise**, espace distinct des enchères v2 (règle des schémas : aucun indice existant ne bouge) : 0 passe, 1 prendre la retourne, 2 + couleur choisir l'atout au second tour (autre que celle de la retourne). `legal_actions`, `step` et `step_v2` les acceptent pendant la prise ; une action refusée ne change rien (`IllegalAction::Take`).
- **Contrat** : `Contract::value = classic::TAKE_VALUE = 1`, lu `ContractKind::Take` par le barème ; 0 reste la donne annulée (huit passes).
- **Retourne et talon dans `GameState`** : le talon n'est pas stocké carte par carte. C'est ce qui n'est dans aucune main, hors retourne. Seul son ordre est gardé, par son rang de permutation (code de Lehmer, 11! < 2²⁶), dans un nouveau champ `turn_up: u32` : bits 0–25 le rang, 26–30 la retourne, 31 « retourne présente ». `GameState` passe de 92 à **96 octets, le maximum** : tout champ futur devra tenir dans des octets existants ou être justifié par une mesure.
- **Donne** : `deal_turn_up(dealer, paquet, règles)` (cartes 5s à 5s + 4 au siège s, 21e en retourne, onze dernières en talon ; même paquet, même donne). Complément après la prise : la retourne et deux cartes au preneur, trois aux autres, dans l'ordre du talon en partant du joueur après le donneur. Le rang est alors effacé de l'état : il dirait qui a reçu quoi.
- **Information cachée** : `masked_view` efface le rang du talon et garde la retourne, publique, dans la main du preneur tant qu'il ne l'a pas jouée. Test : la vue d'un siège pendant la prise ne dépend ni de l'ordre du talon ni du partage des cartes qu'il ne voit pas.
- **Session** : actions `take` et `choose_trump` (la passe reste `pass`), phases `take_round_1` et `take_round_2` déjà prévues par le schéma v1, contrat `{"kind":"take"}` (jamais une enchère), `turned_card` dans `deal_started` et dans la vue, `hand_dealt` privé une seconde fois après la prise (main de huit cartes). Le snapshot de confiance garde la retourne et le talon ordonné ; `Match::restore_with` restaure sous des règles déjà validées, pour les tests des profils encore fermés (`restore` les refuse toujours). Ajouts compatibles avec le schéma v1 : champs absents hors classique.
- **Pas encore** :
  - le barème classique (CLA-02) : une donne classique jouée jusqu'au bout ne se marque pas encore, `deal_breakdown` rend `NotImplemented` (la session paniquerait ; profil fermé) ;
  - les bots (CLA-03) : ceux de la session passent par règle pendant la prise ; l'arène et la boucle de match ne donnent pas encore à la retourne ; la déterminisation ne place pas encore la retourne chez le preneur ; les croyances ne déduisent rien de la prise ;
  - le CFN (X-01) : la prise s'y écrit comme des enchères sans offre ;
  - playgen ne connaît pas la classique (`unreachable!`, déjà refusé sous tes règles).
- **Benchmark**, en alternance avec `master` (deux passes chacun, ns par rollout) : 841–859 / 1294–1295 / 1345–1346 / 1159–1166, contre 866–869 / 1299–1334 / 1359–1363 / 1186–1191. Pas de régression malgré les 4 octets de plus.
- **Tests** : T01 (donne partielle puis complément, pour chaque preneur et aux deux tours), T10 (deux tours, huit passes, masques et refus), rang du talon aller-retour, visibilité avant et après la prise, 3 000 donnes classiques jouées au hasard avec et sans annonces (32 cartes, huit plis, 162 points) ; côté session, prise, annulation, refus, vues sans carte du talon, événements privés, snapshot pendant la prise et le jeu.

### CLA-02 · Score classique
- `classic_score` dans `engine/scoring.rs` (§7.3, ARB-08). Toutes les politiques de score ont désormais leur barème ; la variante `ScoringError::NotImplemented` reste pour une politique future.
- Réussite : `P_T ≥ 82`, toujours. Ni la belote, même adverse, ni les annonces ne comptent pour l'atteindre ; 81/81 chute, sans report.
- Réussite : `T = P_T + B_T + A_T` (+90 si le camp preneur fait les huit plis), `D = P_D + B_D + A_D`. Aucun contrat ajouté (`contract_value` = 0).
- Chute : `T = B_T`. Les annonces du preneur sont perdues, pas transférées (ARB-08, écart assumé à Belote.com). `D = 162 + B_D + A_D` (+90 si la défense fait capot).
- Pas de générale en classique (ARB-08) : les huit plis d'un seul joueur sont un capot.
- Refusés (`Unsupported`) : tout contrat autre qu'une prise, et tout contre.
- Le barème lit déjà les annonces. Leur bout en bout en classique (déclaration, bots) reste à CLA-04.
- Tests : S15 active ; formules et refus en test unitaire ; propriété (jamais négatif, réussite ⇔ P_T ≥ 82) ; les 3 000 donnes classiques de CLA-01 sont désormais marquées ; une donne classique se joue jusqu'au bout dans la session.

### CLA-03 · Bots classique
- **Heuristique de prise** (`bid/classic_take.rs`), commune à tous les bots : force de la main (cinq cartes et la retourne, que le preneur recevra) pour un atout donné. Elle compte les atouts (valet 20, 9 14, as 11, 10 10, roi 4, dame 3, 7 et 8 2), 8 par atout au-delà du deuxième, 11 par as d'à-côté, 5 par 10 gardé par l'as. On prend à partir de 40 : la retourne au premier tour, la meilleure autre couleur au second. Le joueur composite l'appelle pendant `Phase::Taking`, quelle que soit sa stratégie d'enchère : aucun modèle n'a été entraîné pour la classique.
- **Boucles** (`game_loop::play_deal`, `play_deal_traced`, `arena::play_deal_hidden`, bots de la session) : les joueurs commencent la donne une fois la prise faite (`init_players` après `take_completed`), sur la main complète. Ils n'observent pas les paroles de prise, publiques et déjà dans l'état. Sans cela, IS-DD aurait initialisé ses croyances sur cinq cartes.
- **Déterminisation et croyances** : `classic::revealed_facts`, appelée depuis `play::belote_facts`, met la retourne chez le preneur (`held`) et l'interdit aux autres (`banned`) tant qu'elle n'est pas jouée. Tout ce qui lit ces faits la respecte : les trois déterminisations, la source uniforme, `retain_valid` et les croyances.
- **Arène** : `paired_deal_state` donne à la retourne sous un profil classique. Les deux bots de tes règles déclarent `house_classic`. La session décide la prise par le joueur principal du bot (`from_engine` traduit les indices de prise).
- **Correctif trouvé en mesurant**, commit séparé : sous la coinche de tes règles, `score_deal` marquait une donne annulée comme la chute d'un contrat à 0 ([0, 162]), et la classique la refusait (l'arène paniquait en fin de donne passée). §7.4 : aucun score. La session n'était pas touchée, elle teste l'annulation avant de marquer. Les écarts appariés mesurés jusqu'ici (AGT-01, TRU, ANN-05) ne sont pas biaisés : les deux bots comparés enchérissent de la même façon, donc une donne passée l'est aux deux tables et ses 162 points s'annulent dans l'écart. Seuls les scores absolus par table l'étaient. `upstream_legacy` est inchangé ; son barème dit toujours `made` sur une donne sans contrat.
- **Mesure** (`docs/measurements/index.jsonl`, 1 000 donnes appariées, graine 2026, `house_classic`) : 0 faute sur 2 000 tables. P0 devance le secours de +20,1 points par donne, IC 95 % [17,5 ; 22,8]. Contrats réussis : 93,0 % contre 78,4 %. **306 tables passées (15 %)** : l'heuristique de prise est prudente. Le seuil n'a pas été réglé, faute de mesure qui compare deux seuils (même heuristique des deux côtés de l'arène).
- **Benchmark**, en alternance avec CLA-01 (deux passes chacun, ns par rollout) : 840–885 / 1310–1313 / 1375–1394 / 1211, contre 840–853 / 1306–1315 / 1380–1392 / 1220–1233. Pas de régression.
- **Tests** : force et seuil sur des mains choisies, prise aux deux tours sur un paquet arrangé, 4 000 donnes au hasard (toujours légale, plus de 60 % prises), mondes après la prise (trois déterminisations, source uniforme, rejet par `retain_valid`), donnes classiques entières jouées par des bots de session (spec de secours et bot heuristique).

### CLA-04 · Classique avec annonces
- Le barème de CLA-02 lisait déjà les annonces (§7.3, ARB-08), et la phase de déclaration d'ANN-03 s'applique telle quelle au premier pli de la classique : rien à changer dans le moteur. Le ticket se réduit aux tests de bout en bout, à l'arène et aux bots.
- **Non-transfert** (ARB-08, écart assumé à Belote.com) : 3 000 donnes classiques avec annonces, jouées jusqu'au bout. En chute, les annonces du preneur ne vont à personne (`T = B_T`), celles de la défense lui restent ; en réussite, toutes comptent.
- **Capot de la défense** : donne arrangée où Est-Ouest ont les huit atouts et tous les maîtres, et où Nord prend au second tour une couleur qu'il n'a pas. Quel que soit le jeu (20 donnes au hasard), la défense fait les huit plis et marque 162 + 90, plus sa belote et ses annonces ; les annonces du preneur sont perdues.
- **Session** : après la prise, chaque siège reçoit en privé ses annonces possibles ; au premier pli, les bots déclarent par la règle fixe (`default_declaration`), puis la donne se marque.
- **Arène** : `arena paired --profile house_classic_announcements` (le profil a toujours les annonces) ; les deux bots de tes règles déclarent ce profil. Mesure (1 000 donnes appariées, graine 2026) : 0 faute sur 2 000 tables, P0 devance le secours de +21,4 points par donne, IC 95 % [18,6 ; 24,2] ; contrats réussis 92,3 % contre 77,7 % ; 306 tables passées, comme sans annonces (même heuristique de prise).

### X-01 · CFN v2
- **Forme retenue** (choix technique, aucune règle de jeu) : la v2 est l'**enregistrement d'une donne**, pas une photo de la position. Elle porte les règles, la donne initiale et toutes les actions, que le moteur rejoue par `step_v2`. L'état ne garde pas les enchères passées : une photo n'aurait pas pu les rendre. Rejouer donne aussi la légalité gratuitement : un fichier illégal est refusé à la lecture.
- Format : `cfn2 <règles> <donneur>:<mains> <retourne> <actions>`.
  - **Règles** : nom du profil et options du `RulesetId` (`house_coinche+atg`).
  - **Retourne** : `<retourne>:<talon dans l'ordre>`, ou `-`.
  - **Actions** séparées par `,` ou `/`. Jetons selon la phase : `p`, `x`, `xx`, `90h`, `120a`, `250s` (capot), `500n` (générale), `t`/`tc` (prise), `!-`/`!4J`/`!3Ah` (déclarations), `Ah` (cartes).
  - Spécification complète dans l'en-tête de `engine/cfn_v2.rs`.
- **API** : `cfn::DealRecord` (`deal`, `from_start`, `push`, `to_cfn2`, `from_cfn2`, `state`) et `cfn::read`, qui lit v1 et v2. `GameState::from_cfn`/`to_cfn` restent la v1 inchangée : la liaison Python (`Env.from_cfn`) ne lit donc pas la v2, et ne peut pas charger un état sous un profil de tes règles avant l'ouverture des profils.
- **Fichier** : `engine/cfn_v2.rs`, sous-module de `cfn.rs` par `#[path]`, pour réutiliser ses lecteurs privés sans déplacer le module upstream. `CfnError` gagne trois variantes (règles, retourne, action), additives.
- **Tests** :
  - aller-retour à chaque action, sous les 13 identifiants de règles ; toutes les formes y passent (tout-atout, sans-atout, générale, coinche, surcoinche, annonces, second tour de prise) ;
  - rejeu identique à la boucle de jeu, score compris ;
  - v1 lue sans changement par `read` ;
  - fixture écrite rejouée jusqu'au score : la donne de CLA-04, 0 contre 312 ;
  - refus des chaînes malformées ou illégales.
- **Reste hors du ticket** :
  - le format binaire `COLVGM02` (`game_replay`) n'a toujours ni profil ni annonces ;
  - l'écriture v1 d'une position tout-atout ou sans-atout panique encore, comme avant : la v2 la remplace.

### ML-01 · Décision sur le pipeline d'entraînement
- **Décision** (`docs/ml-01-decision.md`) :
  - renforcement DMC pour le jeu de la carte, avec une amorce supervisée sur l'IS-DD ;
  - apprenant PyTorch sur le GPU Apple, acteurs = le moteur Rust avec `dmc_net.rs` sur CPU ;
  - sur le Mac, la nuit, 3 h au plus, sous le harnais.
- **Outillage hors du moteur** : `training/`, environnement `.venv-train` (PyTorch 2.16.0, NumPy 2.6.0, versions figées dans `training/requirements.txt`). Aucune dépendance Rust ajoutée, rien de changé dans la bibliothèque `colver-core`.
- **Deux binaires** :
  - `dmc_throughput` : débit des acteurs ;
  - `dmc_forward` : passe avant du moteur sur des observations lues dans un fichier, qui sert à vérifier les exports.
- **Export PyTorch → moteur** : format brut f32 de `DmcNet::from_floats`, poids dans l'ordre (sortie, entrée) de PyTorch. Le commentaire de `dmc_net.rs` dit « in_dim × H », mais `linear_impl` lit bien `w[i * in_dim + k]`. Écart mesuré : 4·10⁻⁶ au plus.
- **Garde-fous** (`training/nightly/`) :
  - état thermique lu par `NSProcessInfo.thermalState`, via ctypes et le runtime Objective-C : ni `sudo` ni dépendance ;
  - mémoire par `kern.memorystatus_level`, alimentation par `pmset -g batt` ;
  - réseau refusé par `sandbox-exec`, en IP entrante et sortante : vérifié par une connexion qui échoue alors que MPS fonctionne ;
  - pause par SIGSTOP et SIGCONT du groupe de processus.
- **Mesure** consignée (`ml01_throughput`) : avec les acteurs et l'apprenant ensemble, en cachée 1024, 17 700 décisions/s côté acteurs et 228 000 échantillons/s côté apprenant. Les acteurs sont le goulot : environ 190 millions de décisions par nuit de 3 h.
- **Baseline** inchangée : la bibliothèque n'a pas changé. Les trois vérifications de la CI passent sans erreur.

### ML-02 · Schémas versionnés et manifeste
- **Nouveau module `ml`** (`colver-core/src/ml/`), sans dépendance ajoutée :
  - `schema.rs` nomme et dimensionne les encodages : `play_v2` (532), `play_cards_32`, `bid_v2` (69), `take_v1` (6), `declaration_v1` (5). Un nom désigne un encodage figé ; on n'en modifie pas un, on en crée un nouveau.
  - `play_obs.rs` : observation de jeu `play_v2`, commune à tous les profils.
  - `manifest.rs` : manifeste des poids.
- **`play_v2`**, 532 flottants dans [0, 1] :
  - contenu : profil et options, main, cartes jouées et pli en cours par siège relatif, entameur, contrat (atout parmi 6 dont TA et SA, nature points/capot/générale/prise, valeur, preneur, coinche), plis et points, belote, déclarations par siège (nature, connue), cartes révélées par une annonce, retourne, prise au second tour, enchères par siège (depuis `EnvTracking::bid_history`) ;
  - cartes en indice physique : l'atout est dit par le contrat, sans permuter les couleurs ;
  - **information cachée** : les déclarations et la retourne sont lues après les mêmes masques que `agent::masked_view`, et jamais les mains des autres. Le test `hidden_information_is_never_read` le vérifie : même observation depuis la vue masquée et depuis des mains adverses tirées au hasard, sous les 13 identifiants de règles.
- **Manifeste** `<poids>.manifest` :
  - texte `clé=valeur` comme `Ruleset::canonical` ;
  - architecture `dmc_mlp`, schémas, taille cachée, profils couverts, taille et FNV-1a 64 des poids, commit, licence ; clés libres `metric.*` et `note.*` ; toute autre clé inconnue est refusée.
  - Le moteur vérifie taille, empreinte et nombre de flottants de l'architecture avant de construire le réseau. Rien n'est deviné d'après la taille pour ces fichiers.
- **Branchement** :
  - `agent::models::DmcWeights` lit le manifeste s'il existe ; sinon, l'ancienne détection, inchangée ;
  - `DmcPlayer` écrit `play_v2` quand le manifeste le demande ;
  - `AgentSpec::check_untrained` accepte `play.model` hors `upstream_legacy` si son manifeste couvre le profil. Pour le tout-atout et le sans-atout, il faut qu'il couvre `house_coinche`. Les autres modèles restent refusés hors `upstream_legacy`.
- **Python** : `write_manifest` et `fnv1a64` dans `training/colver_train/model.py`. `check_export.py` vérifie qu'un réseau `play_v2` exporté avec son manifeste donne les mêmes valeurs Q dans le moteur (écart de 1,7·10⁻⁶) ; `dmc_forward` gagne le mode `manifest`.
- **Tests** : 8 dans `ml` et 3 dans `tests/ml_manifest.rs`. Ce dernier couvre les profils ouverts exactement par le manifeste, le refus des poids abîmés, et 100 donnes entières jouées sans faute par des bots `play_v2` (poids aléatoires) sous la coinche et les deux classiques.
- **Reste pour ML-03** : l'observation des enchères sous tes règles. Sa forme dépend de la méthode d'apprentissage des enchères, choisie en ML-03 (note de ML-01).
- **Effets** :
  - ni règle ni coups légaux touchés, `upstream_legacy` inchangé ;
  - les modèles existants restent valables sous `upstream_legacy` seulement, lus comme avant.

