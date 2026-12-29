# Tickets techniques — moteur `colver-fork`

**Date :** 21 décembre 2026 — **Base :** `docs/analyse-ecarts-regles-maison.md`  
**Statut :** proposition à valider par le propriétaire. Aucun ticket n'est commencé.

## Conventions

- **Taille** : S ≈ 4 h, M ≈ 8–12 h, L ≈ 20–30 h de travail actif, tests compris. Ordres de grandeur
  avant tout prototype, à réviser après chaque lot.
- **Dépend de** : tickets à terminer avant. **Arbitrage** : décision du §9 de `house-rules.md` qui fixe
  la règle (tous les arbitrages sont résolus au 21 décembre 2026).
- **Définition de terminé, commune à tous les tickets** :
  1. tests nouveaux écrits avant le code, tous exécutés ;
  2. `cargo test -p colver-core` complet sans changement d'attendu pour `upstream_legacy`, et corpus
     T-004 identique ;
  3. si la règle est visible par un joueur : exposée par `colver-session` (vue, action, événement)
     avec un test de vue ;
  4. compte rendu au format de `AGENTS.md`, mentionnant les valeurs DD, modèles et schémas périmés ;
  5. toute règle ajoutée par la politique de repli est écrite au §9 de `house-rules.md` avec sa source.

## Vue d'ensemble

```text
Lot 0  Socle          T-001  T-002  T-003  T-004
                                         │
Lot 1  Session        SES-01 → SES-02 → SES-03 → SES-04
       (legacy)                  └──→ SES-05 → SES-06        ⇒ débloque la tranche verticale belote-app
                                         │
Lot 2  Ruleset        RUL-01 → RUL-02 → RUL-03 ; RUL-04
                         │
Lot 3  Coinche        PLY-01 ; BID-01 ; SCO-01 → SRCH-01 → AGT-01   ⇒ house_coinche couleur jouable
       couleur           │
Lot 4  Actions v2     ACT-01
                         ├──→ Lot 5 Générale   GEN-01 → GEN-02 ; GEN-03
                         └──→ Lot 6 TA/SA      TRU-01 → TRU-02 ; TRU-03 ; TRU-04 ; TRU-05 → TRU-07 → TRU-06
Lot 7  Annonces       ANN-01 → ANN-02 → ANN-03 → ANN-04 ; ANN-05
Lot 8  Contrée        CON-01
Lot 9  Classique      CLA-01 → CLA-02 ; CLA-03 ; CLA-04
Transverse            X-01 (CFN v2)            P1 : ML-01 → ML-02 → ML-03
Lot 10 Livraison app  REL-01 ; OPEN-01 (accord du propriétaire)
```

**Ordre validé par le propriétaire le 21 décembre 2026 (cahier §12 mis à jour).** D'abord la
**coinche maison en couleur** (lots 2–3) : c'est la
variante la plus jouée, elle pose la politique de score et la légalité par profil dont toutes les
autres extensions ont besoin, et elle donne au plus tôt un profil maison jouable de bout en bout.
TA/SA est l'extension la plus invasive pour le solveur ; elle passe ensuite, avec la générale,
derrière un schéma d'actions défini une seule fois (ACT-01).

**Toutes les variantes dès la fondation.** Les tickets de fondation (RUL-01, RUL-02, ACT-01) conçoivent
leurs types pour toutes les variantes P0 (TA/SA, générale, annonces, contrée, classique), même si seul
`upstream_legacy` est accepté au départ. Une extension ajoute une politique, ses valeurs et ses tests ;
elle ne refond pas les types.

---

## Lot 0 — Socle (ENG-00)

### T-001 · Audit et baseline à jour — S
**Dépend de** : rien.  
Corriger `docs/audit-technique.md` selon `analyse-ecarts-regles-maison.md` §5 et consigner la baseline
(commit, versions, commandes, résultats, liste des tests ignorés avec raison connue ou inconnue).  
**Acceptation** : plus aucune contradiction interne ; baseline rejouable par la skill `baseline-moteur`.  
**Tests** : aucun code ; commandes de baseline exécutées et sorties citées.

### T-002 · CI active sur le fork — S
**Dépend de** : rien.  
Adapter `.github/workflows/ci-public.yml`, renommé `ci.yml` (garde `github.repository`), pour exécuter sur ce dépôt
`cargo check --workspace`, `cargo test -p colver-core` et la construction de la roue. Désactiver
`publish.yml` sur le fork (pas de publication PyPI sous le nom `colver`).  
**Acceptation** : CI verte sur une PR de test ; aucune publication possible.  
**Tests** : exécution réelle de la CI.

### T-003 · Build sans feature par défaut — S
**Dépend de** : rien.  
Protéger par `#[cfg(feature = "rand")]` les fonctions de `suit_perm.rs` (l. 518, 539, 565, 579).
Documenter que `dmc_train`, `playgen_gpu` et `gpu_server` ne compilent pas (sources absentes).  
**Acceptation** : `cargo check -p colver-core --lib --no-default-features` passe ; check ajouté à la CI.
Portée limitée à la bibliothèque : 45 des 68 binaires d'outillage exigent `rand` et ne sont pas visés.  
**Tests** : les commandes de la skill `portabilite`.

### T-004 · Corpus de caractérisation `upstream_legacy` — M
**Dépend de** : rien (idéalement T-002).  
Générer un corpus déterministe : par exemple 1 000 donnes seedées jouées par des bots déterministes
(enchère heuristique, jeu `rule`), avec séquence d'actions, contrat et score de chaque donne.
Le stocker sous `colver-core/tests/fixtures/` avec un test qui le rejoue.  
**Acceptation** : test vert, résultat stable entre deux exécutions et deux machines ; procédure de
régénération documentée ; fichier de taille raisonnable (< 1 Mo).  
**Tests** : le test de rejeu lui-même ; une mutation volontaire du barème doit le faire échouer.

---

## Lot 1 — Session sur `upstream_legacy`

Ce lot ne modifie aucune règle. Il donne à `belote-app` une API de partie stable dès le 7 février,
pour que la tranche verticale (backend, puis APK) avance pendant que les règles évoluent dessous.

### SES-01 · Crate `colver-session` : schéma et types lisibles — M
**Dépend de** : T-003.  
Nouvelle crate du workspace, dépendant de `colver-core` sans feature par défaut ; `serde` est ajouté
à la session, pas au cœur. Types : carte
(`"JH"`), siège, équipe, phase, `Action` (enchère, coinche, surcoinche, passe, carte), erreurs stables,
`schema_version`. Conversion unique avec les indices internes (43 enchères, 32 cartes).  
**Acceptation** : conversion bijective sur les 32 cartes et les 43 actions ; exemples JSON de référence
dans `colver-session/schema/`.  
**Tests** : round-trip JSON de chaque type ; bijection exhaustive.

### SES-02 · Match validé — L
**Dépend de** : SES-01.  
`create_match(ruleset, seed)`, `legal_actions(seat)`, `apply_action(seat, action, expected_revision)`,
enchaînement des donnes, rotation du donneur, donne annulée, fin de match. Validation complète avant
mutation ; aucun `panic!` possible depuis l'API.  
**Acceptation** : T12 (action illégale, mauvais siège, carte absente, révision obsolète, action après
fin : snapshot identique avant/après) ; une partie scriptée complète.  
**Tests** : unitaires des erreurs ; fuzzing d'actions aléatoires (au moins 100 000 actions) sans panic.

### SES-03 · Vues filtrées et événements — M
**Dépend de** : SES-02.  
`observe(seat)` et événements publics/privés (donne, enchère, carte, pli, belote, score de donne).  
**Acceptation** : T13 ; aucune donnée cachée (graine, mains adverses) dans une vue ou un événement public.  
**Tests** : invariance d'information (deux mondes ne différant que par les mains adverses → même vue) ;
recherche systématique des cartes adverses dans la sérialisation des vues.

### SES-04 · Snapshot, restauration, rejeu — M
**Dépend de** : SES-02.  
Snapshot de confiance versionné (état, profil + empreinte, RNG, version moteur) ; rejeu du journal.  
**Acceptation** : T14 à chaque phase ; version incompatible rejetée explicitement.  
**Tests** : restauration puis poursuite = mêmes vues et même score ; rejeu = état final identique.

### SES-05 · Bots dans la session — M
**Dépend de** : SES-02.  
Brancher `AgentSpec` : bot de secours (heuristique), bot de recherche (IS-DD en mondes `uniform` ou
`playgen` CPU, jamais `sidecar`), budget de temps, coup légal de secours en cas de dépassement ou
d'erreur. Chaque joueur observe toutes les actions (règle de `docs/agents.md`).  
**Acceptation** : partie complète 1 humain scripté + 3 bots ; T16.  
**Tests** : budget dépassé → coup légal ; modèle absent → bot de secours ; aucun bot ne lit l'état complet.

### SES-06 · Bindings PyO3 de session — M
**Dépend de** : SES-03, SES-04, SES-05.  
Module Python mince au-dessus de `colver-session`, JSON ou types Python typés, `allow_threads` autour
des calculs de bots.  
**Acceptation** : script Python jouant une partie complète ; deux décisions de bots en parallèle sur
deux threads sont plus rapides qu'en série.  
**Tests** : pytest de bout en bout ; test de concurrence ; stubs `.pyi` à jour.

---

## Lot 2 — Fondation `Ruleset`

### RUL-01 · Type `Ruleset`, profils, empreinte — M
**Dépend de** : T-004.  
`Ruleset` typé et immuable ; profils `upstream_legacy` (seul accepté au départ), `house_coinche`,
`house_contree`, `house_classic`, `house_classic_announcements` (rejetés tant que non implémentés) ;
sérialisation canonique et empreinte. Dans `GameState`, seulement un identifiant compact (1–2 octets)
vers une table statique, pour rester sous 96 octets et compatible avec la copie brute de `colver-py`.  
**Acceptation** : corpus T-004 identique ; benchmark sans régression au-delà du bruit mesuré (plusieurs passes, voir audit) ; combinaison non prévue rejetée avec erreur explicite.  
**Tests** : validation des profils ; stabilité de l'empreinte ; assert de taille de `GameState`.  
**Suite de SES-04** : ajouter l'empreinte du profil au snapshot de confiance (`SNAPSHOT_VERSION`
incrémenté) et refuser la restauration si elle ne correspond plus. SES-04 ne stocke que
l'identifiant du profil, faute d'empreinte définie avant ce ticket.

### RUL-02 · Politique de score et `ScoreBreakdown` — M
**Dépend de** : RUL-01.  
Extraire le barème actuel en politique `upstream_legacy`. Entrée : résultat brut de la donne (points de
plis, plis par joueur, belotes, annonces retenues, contrat, multiplicateur). Sortie : `ScoreBreakdown`
(points de plis, critère de réussite, valeur du contrat, primes, crédité par équipe). Harnais de
fixtures tabulées chargeant S01–S25 du règlement.  
**Acceptation** : corpus T-004 identique ; harnais en place, fixtures maison marquées `#[ignore]`
jusqu'à leur ticket ; IS-DD (`deal_score_delta`) passe par la même politique.  
**Tests** : fixtures legacy existantes réexprimées dans le harnais.

### RUL-03 · Fin de match configurable — S
**Dépend de** : RUL-01, SES-02.  
Cible portée par le profil (1000 par défaut en maison, 501/701/1500/2000) ; égalité au vainqueur de la
dernière donne en maison ; suppression du biais N-S pour les profils maison.  
**Arbitrage** : ARB-09 résolu (dernière donne, puis preneur réussi ou défense).  
**Acceptation** : T11 ; `upstream_legacy` garde exactement son comportement.  
**Tests** : franchissement simultané, égalité, donne annulée en fin de match.

### RUL-04 · Plis par joueur — S
**Dépend de** : RUL-01.  
Mémoriser le gagnant de chaque pli (2 bits × 8 plis suffisent) pour détecter capot d'équipe et
générale individuelle, y compris celle du partenaire.  
**Acceptation** : T06 ; taille de `GameState` toujours ≤ 96 octets ; benchmark sans régression au-delà du bruit mesuré.  
**Tests** : 8 plis répartis dans un camp = capot sans générale ; 8 plis d'un joueur = générale détectée.

---

## Lot 3 — Coinche maison en couleur

### PLY-01 · Légalité couleur maison — M
**Dépend de** : RUL-01.  
PLAY-01 à PLAY-09 : sous-coupe obligatoire quand l'adversaire est maître et qu'on ne peut pas
surcouper ; partenaire maître : défausse libre, mais si l'on coupe, monter si possible.  
**Acceptation** : T03 ; masques exacts ; `upstream_legacy` inchangé ; compte rendu signalant la
péremption des valeurs DD des profils maison.  
**Tests** : un test par branche de l'arbre de décision PLAY, dans les deux profils ; 10 000 donnes
aléatoires sans masque vide.

### BID-01 · Enchères coinche maison — S
**Dépend de** : RUL-01.  
Multiplicateurs ×2/×4 portés par le profil ; capot 250 (coinche) ou 260 (contrée) ; test démontrant
l'impossibilité de surenchérir sur soi-même.  
**Arbitrage** : ARB-01 résolu : après une coinche, seuls le preneur et son partenaire parlent ; le
partenaire du coincheur n'a plus de tour (le tour fantôme de Colver disparaît sous les profils maison).  
**Acceptation** : T04 ; séquences d'enchères maison documentées.  
**Tests** : séquences scriptées → contrat, multiplicateur, joueur actif à chaque pas.

### SCO-01 · Score coinche maison sans annonces — M
**Dépend de** : RUL-02, RUL-04, BID-01.  
Seuil de 82, `M × (…)` en réussite multipliée, chute multipliée en entier, belote protégée, base
162 sur capot, prime défense de 90, générale spontanée détectée sans changer le contrat.  
**Arbitrage** : ARB-05 résolu (annonces défense perdues sur victoire coinchée, prime défense et belote
défense dans l'assiette multipliée). Fixture supplémentaire : S20.  
**Acceptation** : S01, S02, S05, S06, S08, S09, S10, S11, S12, S13, S16, S17, S20 verts.  
**Tests** : harnais RUL-02 ; cas ARB-05 en `#[ignore]` ; propriété : aucune donne n'a un score négatif.

### SRCH-01 · Recherche sous profil maison — L
**Dépend de** : PLY-01, SCO-01.  
Solveur DD : bornes et sortie sans 152/162/252 en dur, capot maison, légalité issue du moteur partout.
IS-DD : conversion points → score par la politique du profil. Copies de la logique de jeu
(`card_beliefs`, `belief_state`, `game_replay`, `playgen/infer`, `rollout`, `rule_player`, `maxi`) :
les rendre dépendantes du profil ou les exclure des bots des profils maison (déductions « ne pisse pas »
fausses sous sous-coupe obligatoire).  
**Acceptation** : aucun coup illégal exploré ni joué sous `house_coinche` (assertion en test sur
10 000 donnes) ; tests DD existants verts sous `upstream_legacy`.  
**Tests** : comparaison solveur / force brute sur petites fins de donne dans les deux profils ;
déterminisation ne produisant que des mondes compatibles avec la sous-coupe obligatoire.

### AGT-01 · Arène par profil et bot P0 `house_coinche` — M
**Dépend de** : SRCH-01, SES-05.  
Arène appariée par profil ; spec TOML d'un bot P0 (enchère heuristique + IS-DD) et d'un bot de secours.  
**Acceptation** : critères AI-04 : 0 coup illégal, 0 crash, 0 fuite ; latence p95 mesurée ; avantage
mesuré du bot de recherche sur le bot de secours sur 1 000 donnes appariées, avec intervalle.  
**Tests** : arène reproductible (même seed = mêmes résultats).

---

## Lot 4 — Schéma d'actions v2

### ACT-01 · Espace d'actions d'enchères v2 et masque élargi — M
**Dépend de** : RUL-01.  
Définir une seule fois l'espace d'actions cible : 9 montants × (4 couleurs + TA + SA), capots,
générales, passe, coinche, surcoinche ; les 43 indices historiques restent valides sous `upstream_legacy`.
Masque `u128` (ou type dédié) au lieu de `u64`. Les actions non autorisées par le profil sont
toujours masquées.  
**Acceptation** : schéma versionné documenté ; `upstream_legacy` utilise exactement l'ancien masque ;
`colver-session` traduit les deux.  
**Tests** : bijection index ↔ action ; masques par profil ; benchmark des enchères.

---

## Lot 5 — Générale

### GEN-01 · Contrat générale et enchères — M
**Dépend de** : ACT-01, RUL-04.  
`ContractKind::{Points, Capot, Generale}` avec siège déclarant ; générale supérieure au capot ;
objectif : 8 plis du déclarant seul.  
**Arbitrage** : le déclarant entame (ARB-07) ; la générale ne se coinche pas (ARB-10) et clôt immédiatement les enchères (ARB-11).  
**Acceptation** : T05, T06 ; générale masquée quand le profil l'interdit.  
**Tests** : séquences d'enchères avec générale ; pli gagné par le partenaire → chute.

### GEN-02 · Score de la générale — S
**Dépend de** : GEN-01, SCO-01.  
**Arbitrage** : base 162, réussie 662 hors bonus (ARB-07) ; multiplicateur toujours 1 (ARB-10) ; aucun plafond (ARB-12).  
**Acceptation** : S18 et S19 verts.  
**Tests** : réussite, chute ; coinche et surcoinche absentes du masque après une générale.

### GEN-03 · Objectif de recherche pour la générale — L
**Dépend de** : GEN-01, SRCH-01.  
Objectif « le déclarant gagne tous les plis » dans le solveur (plis par joueur dans la clé de
transposition et l'objectif) ; IS-DD ne peut pas utiliser la conversion monotone actuelle.  
**Acceptation** : le bot ne demande une générale que si son évaluation la justifie ; à défaut, la
générale est exclue des enchères des bots (documenté) sans bloquer les humains.  
**Tests** : fins de donne où seul le partenaire peut gagner un pli.

---

## Lot 6 — Tout Atout / Sans Atout

### TRU-01 · Modes d'atout : valeurs, forces, gagnant du pli — M
**Dépend de** : RUL-01.  
`Trump::{Suit, AllTrump, NoTrump}` (étendre `ContractType`) ; tables de valeurs et de force par mode ;
`trick_winner`, `trick_points`.  
**Acceptation** : T02 ; total 152 + 10 vérifié dans les trois modes.  
**Tests** : 10 000 donnes aléatoires par mode, somme des points = 162 ; comparaisons de cartes.

### TRU-02 · Légalité TA/SA — S
**Dépend de** : TRU-01, PLY-01.  
TA : fournir et monter, partenaire compris ; SA : fournir sans monter ; sinon défausse libre.  
**Acceptation** : T03 pour TA et SA.  
**Tests** : masques exacts par cas.

### TRU-03 · Belotes en TA et SA — S
**Dépend de** : TRU-01.  
Une belote par couleur en TA (jusqu'à 4, éventuellement chez un même joueur), aucune en SA ;
généraliser `belote_facts`.  
**Arbitrage** : ARB-04 résolu (détection et annonce automatiques, `belote_facts` reste valide).  
**Acceptation** : T08.  
**Tests** : quatre belotes TA, zéro SA ; déductions de déterminisation correctes en TA.

### TRU-04 · Enchères TA/SA — M
**Dépend de** : ACT-01, TRU-01.  
**Acceptation** : actions TA/SA légales seulement si le profil les autorise ; T05.  
**Tests** : séquences mêlant couleur, TA, SA, capot.

### TRU-05 · Solveur et recherche en TA/SA — L
**Dépend de** : TRU-02, SRCH-01.  
Ordre des coups, maître du pli, élagages, symétries de couleurs (`suit_perm.rs`) par mode.  
**Acceptation** : solveur conforme à la force brute en TA/SA ; benchmark mesuré (la perte de
performance est acceptée si documentée).  
**Tests** : petites fins de donne en TA et SA.

### TRU-07 · Joueurs heuristiques et croyances en TA/SA — M
**Dépend de** : TRU-05.  
Le jeu de la carte des bots en TA/SA, hors recherche (faite par TRU-05) :
- joueurs heuristiques : `rule_player` (joueur de secours des bots), politiques de rollout
  (`rollout.rs`, méthodes ISMCTS) et jeu de `maxi`, avec une logique simple par mode (TA : pas de
  coupe, faire valets et 9, monter quand il le faut ; SA : encaisser as et dix, puis les couleurs
  longues). Ce sont des choix de comportement de bot, pas des règles ;
- croyances (`card_beliefs`, `belief_state`) : ne plus lire une enchère TA/SA comme une couleur, et
  ajouter la déduction du TA (fournir sans monter → rien de plus fort dans la couleur demandée)
  dans `play_deduction`, reportée par TRU-02 ; `game_replay` la suit ;
- session : lever le garde-fou TA/SA de `Bot::decide` pour le jeu de la carte (joueur principal
  consulté, secours sûr) ; une méthode de jeu qui ne connaît pas TA/SA (modèle entraîné sous
  `upstream_legacy`) est refusée explicitement pour ces contrats.

Les enchères (TRU-06) et les modèles neuronaux (schémas ML) restent hors périmètre.  
**Acceptation** : aucun lecteur de l'atout comme couleur (`trump_suit()`, `Suit::from_u8` sur
`contract.trump` ou `last_bid_suit`) n'est atteignable par un bot en jeu TA/SA ; les bots de la
session jouent une donne TA/SA avec leur joueur principal.  
**Tests** : milliers de donnes TA/SA par joueur heuristique sans coup illégal ni panique ; mondes
compatibles avec l'historique TA (déduction comprise) ; donne TA complète jouée par les bots de la
session.

### TRU-06 · Heuristique d'enchères TA/SA — M
**Dépend de** : TRU-04, TRU-07 (le taux de réussite se mesure avec des bots qui savent jouer TA/SA).  
Aucun bot actuel ne sait évaluer une main pour TA/SA, ni réagir sans danger à une enchère TA/SA
adverse (les enchérisseurs lisent `last_bid_suit` comme une couleur) : lever le garde-fou de
`Bot::decide` pour les enchères.  
**Acceptation** : en arène, le bot annonce TA/SA à une fréquence non nulle et son taux de réussite est mesuré.  
**Tests** : mains typiques (quatre valets, cinq as…) → enchère attendue.

---

## Lot 7 — Annonces

### ANN-01 · Détection des combinaisons — M
**Dépend de** : rien (fonctions pures).  
Suites de 3 à 8 sur l'ordre naturel, carrés valides, chevauchements autorisés, carrés de 7/8 exclus.  
**Acceptation** : toutes les combinaisons d'une main détectées.  
**Tests** : cas du règlement ; carré et suite partageant une carte ; exhaustif sur un échantillon de mains.

### ANN-02 · Comparaison et attribution — M
**Dépend de** : ANN-01.  
Hiérarchie (valeur, carré > suite à 100, rang du carré, hauteur, couleur d'atout) ; attribution au
camp vainqueur ; égalité : seules les annonces maximales à égalité sont retenues.  
**Arbitrage** : ARB-02 (carrés SA : A 200, 10 150, autres 100 ; TA = couleur) et ARB-03 résolus.  
**Acceptation** : tests complémentaires du §8 du règlement verts.  
**Tests** : « deux cents égaux + tierce du partenaire → 100/100, tierce perdue » ; suites longue et
courte à hauteur égale.

### ANN-03 · Phase de déclaration — L
**Dépend de** : ANN-02, SES-03.  
Actions déclarer / renoncer, événements privés puis publics, résolution et révélation au moment
prescrit. Aucune comparaison avec des annonces secrètes dans une observation.  
**Arbitrage** : ARB-03 résolu (déclaration avant sa première carte, comparaison à la fin du premier pli,
révélation des seules combinaisons retenues au début du deuxième).  
**Acceptation** : T07 ; T13 étendu aux annonces.  
**Tests** : information visible par chaque siège à chaque étape.

### ANN-04 · Score avec annonces — S
**Dépend de** : ANN-02, SCO-01.  
**Acceptation** : S03, S04, S07, S21 verts ; annonces du preneur perdues en chute.  
**Tests** : harnais RUL-02.

### ANN-05 · Annonces, bots et recherche — L
**Dépend de** : ANN-03, SRCH-01.  
Politique de déclaration des bots (déterministe au départ : meilleure annonce) ; déterminisation
contrainte par les combinaisons révélées ; annonces intégrées au score des mondes IS-DD.  
**Acceptation** : aucun monde échantillonné incompatible avec une annonce révélée ; arène avec annonces.  
**Tests** : mondes après révélation d'un carré ou d'une suite.

---

## Lot 8 — Contrée maison

### CON-01 · Profil `house_contree` — M
**Dépend de** : SCO-01, BID-01.  
Réussite `P_T + B_T ≥ C`, contrat non ajouté au score en réussite, capot 260, dernier pli à 100 en
capot et 350 en générale.  
**Arbitrage** : ARB-06 résolu (formules contrées de Belote.com, litige = chute, ni TA/SA ni annonces).  
**Acceptation** : S14, S22, S23, S24, S25 verts.  
**Tests** : harnais RUL-02.

---

## Lot 9 — Belote classique

### CLA-01 · Donne partielle et prise en deux tours — L
**Dépend de** : RUL-01, SES-02.  
Cinq cartes, retourne publique, tour 1 (prendre la couleur retournée ou passer), tour 2 (choisir une
autre couleur ou passer), annulation, donne complémentaire (retourne + 2 au preneur, 3 aux autres).
Nouvelle phase et actions `Take`, `Pass`, `ChooseTrump`. Futures cartes absentes des observations.  
**Acceptation** : T01 (donne partielle), T10 ; `GameState` ≤ 96 octets.  
**Tests** : conservation des 32 cartes ; visibilité avant et après prise.

### CLA-02 · Score classique — S
**Dépend de** : CLA-01, RUL-02.  
Seuil de 82 même avec belote adverse, litige 81/81 = chute sans report, capot +90.  
**Acceptation** : S15 vert.  
**Tests** : harnais RUL-02.

### CLA-03 · Bots classique — M
**Dépend de** : CLA-01, SRCH-01.  
Heuristique de prise ; déterminisation plaçant la retourne chez le preneur.  
**Acceptation** : arène classique, 0 coup illégal.  
**Tests** : mondes respectant la retourne.

### CLA-04 · Classique avec annonces — S
**Dépend de** : CLA-02, ANN-04.  
**Arbitrage** : ARB-08 résolu (annonces du preneur perdues en chute, capot défense +90).  
**Acceptation** : tests du non-transfert et du capot défense verts.

---

## Transverse

### X-01 · CFN v2 — M
**Dépend de** : TRU-01, GEN-01, ANN-03 (peut avancer par incréments).  
Ajouter profil, mode d'atout, générale, annonces, retourne et historique d'enchères ; versionner le
format ; lire sans changement les CFN v1.  
**Tests** : round-trip CFN v1 et v2 ; fixtures de bout en bout rejouables.

## Lot 10 — Livraison à `belote-app`

Ajouté le 29/12/2026, à la création du dépôt `belote-app` (privé), dont ces deux tickets bloquent le
découpage (`belote-app/docs/tickets.md`).

### REL-01 · Roue publiée sur tag — S
**Dépend de** : SES-06.  
Un tag `fork-vX.Y.Z` construit la roue `colver` (abi3) pour Linux x86_64 et aarch64 (le VPS) et macOS
arm64 (le développement), et l'attache à une release GitHub du fork avec ses empreintes SHA-256. Jamais
sur PyPI : le nom `colver` appartient à upstream, et `publish.yml` reste inerte (T-002). La roue ne
contient pas le site (même contrôle qu'en CI).  
**Acceptation** : la roue téléchargée depuis la release s'installe dans un environnement neuf et joue
une partie `upstream_legacy` complète via `colver.session`.  
**Tests** : job de release vérifié sur un tag de test ; empreintes publiées identiques aux fichiers.

### OPEN-01 · Ouverture des profils de tes règles — S
**Dépend de** : fin du développement du moteur, **accord explicite du propriétaire**.  
`Ruleset::new` accepte les profils `house_*` et leurs options valides ; la session et les bindings les
exposent. Les profils restent refusés d'ici là, comme décidé par le propriétaire.  
**Acceptation** : chaque profil P0 se crée depuis Python ; une combinaison invalide reste refusée avec
un message.  
**Tests** : création de chaque profil via `colver.session` ; refus des combinaisons hors profil.

---

### P1 — Neuronal

- **ML-01 · Décision sur le pipeline d'entraînement — S.** Le code d'entraînement n'est pas dans le
  dépôt. Options : demander les sources à l'auteur upstream, reconstruire sur Candle CPU/Metal, ou
  entraîner en PyTorch hors du moteur puis exporter. Livrable : note de décision et petit prototype
  mesuré.
- **ML-02 · Schémas versionnés et manifeste — M.** Observations et actions par profil, fin de la
  détection par taille de fichier.
- **ML-03 · Entraînement par profil gelé — L+.** Seulement après gel des règles du profil et AGT-01.

---

## Charge estimée et arbitrage de calendrier

| Lots | Estimation |
|---|---:|
| 0 Socle | ~22 h |
| 1 Session | ~75 h |
| 2 Ruleset | ~28 h |
| 3 Coinche couleur | ~60 h |
| 4 Actions v2 | ~10 h |
| 5 Générale | ~40 h |
| 6 TA/SA | ~63 h |
| 7 Annonces | ~74 h |
| 8 Contrée | ~10 h |
| 9 Classique | ~43 h |
| X-01 CFN v2 | ~10 h |
| **Total moteur et session, hors backend, mobile et P1** | **~435 h** |

Ces chiffres sont des ordres de grandeur, probablement pessimistes. Le cahier v0.3 retenait un
budget de référence de 227 h pour une échéance au 15 avril 2027.

**Décision du propriétaire (21 décembre 2026)** : projet personnel, le périmètre complet est conservé
et prime sur la date. Aucune variante ni aucune force de bot n'est réduite pour tenir un calendrier ;
le temps réellement passé se constate au fil des lots. Ne pas reproposer d'arbitrage de périmètre au
motif d'un dépassement de charge.
