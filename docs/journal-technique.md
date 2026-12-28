# Journal technique

Historique, ticket par ticket, des choix techniques et de la baseline des tests. À consulter
au besoin, et à compléter à la fin de chaque ticket : c'est ici, et non dans `AGENTS.md`, que
s'écrit ce qui change d'un ticket à l'autre.

Les autres historiques ont leur propre fichier :
- règles de jeu et arbitrages : `docs/rules/house-rules.md` §9 ;
- mesures (arène, benchmarks longs) : `docs/measurements/index.jsonl` ;
- écarts entre tes règles et le code : `docs/analyse-ecarts-regles-maison.md`.

## Baseline actuelle

| Commande | Résultat | Depuis |
|---|---|---|
| `cargo test -p colver-core` | 443 passés, 0 échec, 57 ignorés. Les ignorés comprennent un doctest et 4 groupes de fixtures de tes règles (ANN-04, GEN-02, CON-01, CLA-02). Corpus compris. | ACT-01 |
| `cargo test -p colver-session` | 59 passés, 0 échec | ACT-01 |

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
