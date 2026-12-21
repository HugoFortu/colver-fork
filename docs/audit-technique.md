# Audit technique ENG-00 — Colver fork

**État :** audit initial mis à jour par T-001 ; baseline consignée  
**Révision de référence :** `3360204` (`master`, fusion de la PR #2, après T-002, T-003 et T-004)  
**Date :** 21 décembre 2026

## Historique

| Version | Révision inspectée | Changements |
|---|---|---|
| 1 | `244e842` | Audit initial ENG-00 (lecture statique, première baseline). |
| 2 | `3360204` | T-001 : contradictions supprimées (résumé « cargo absent », `python/colver/web/` déjà retiré), constats de l'[analyse des écarts](analyse-ecarts-regles-maison.md) §1 intégrés, résultats de T-002/T-003/T-004 reportés, tests ignorés inventoriés, baseline rejouée sur `3360204`, organisation des guides d'agents réalisée. |

## Portée et méthode

Le cahier des charges `cahier-des-charges-technique-belote.md` a été lu intégralement. L'audit
reste limité à ENG-00 : lecture du dépôt, points d'intégration, baseline reproductible et
organisation documentaire. Il ne modifie aucune règle de jeu et ne lance aucun entraînement.

Les éléments marqués **Vérifié** proviennent du dépôt ou d'une commande exécutée, dont la sortie
est résumée ici. Les éléments marqués **Hypothèse** sont des conclusions de portabilité ou
d'architecture qu'une compilation ou une mesure doit encore confirmer.

## Résumé

Le dépôt est un moteur Rust de belote contrée complet, pas un squelette : règles et simulation,
solveur double-dummy, recherches IS-DD et IS-MCTS, agents, inférence CPU de plusieurs familles de
réseaux, bindings PyO3 et WASM, outils de benchmark et arène. Les bons points de réutilisation
sont les cartes en bitset, le jeu de la carte, le solveur, les interfaces `Player`/`AgentSpec`,
l'inférence CPU et l'arène.

Le modèle de règles ne représente qu'un profil, le comportement historique de Colver
(`upstream_legacy`) : quatre couleurs d'atout, 43 actions d'enchères, contrat points ou capot,
barème « points faits + demandés ». TA, SA, générale, annonces, contrée et classique maison
demandent des évolutions transversales (contrat, légalité, score, encodages ML) décrites dans
[l'analyse des écarts](analyse-ecarts-regles-maison.md) et découpées dans [les tickets](tickets.md).

La baseline est établie et rejouable : sur `3360204`, `cargo test -p colver-core` donne
**383 passés, 0 échoué, 53 ignorés** (52 tests et un doctest), corpus `upstream_legacy` compris.
La CI tourne sur le fork et la bibliothèque compile sans feature par défaut. Deux limites
structurantes restent : le code d'entraînement est absent du dépôt, et le moteur ne valide pas
les actions en build release.

## État du dépôt et architecture réelle

### Provenance et environnement

- **Vérifié :** remote `origin` = `github.com/HugoFortu/colver-fork` ; fork de `Avo-k/colver`
  (MIT). `master` est la ligne principale du fork ; chaque ticket passe par une branche
  thématique et une PR.
- **Vérifié :** `LICENSE` (MIT) ; les manifests Cargo et `pyproject.toml` déclarent MIT. Les
  quatre fiches de modèles `docs/hf/{belief-v4,bid-v6,doudou50,playgen-v2}/README.md` déclarent
  `license: mit`. Les poids eux-mêmes ne sont pas dans le dépôt.
- **Vérifié :** le site FastAPI `python/colver/web/` a été retiré par `244e842` ; le paquet
  `python/colver/` ne contient plus que l'API typée du binding, le chargement de modèles et la
  version.

### Structure observée

| Zone | Contenu | Rôle / réutilisation |
|---|---|---|
| `colver-core/src/engine/` | `card`, `state`, `bidding`, `play`, `trick`, `scoring`, `game`, `cfn` | Primitives, état, enchères, légalité, transitions, score, notation CFN. Base à conserver ; les règles maison passeront par un profil (`Ruleset`), pas par des branches dispersées. |
| `colver-core/src/search/` | solveur double-dummy, déterminisation, MCTS, IS-MCTS, IS-DD, rollout | Réutilisable si contrat, score et atouts évoluent. Le solveur voit les quatre mains : c'est un oracle à l'intérieur d'une recherche sur mondes échantillonnés, jamais un agent. |
| `colver-core/src/agent/`, `game_loop.rs`, `worlds.rs` | `Player`, `BidPolicy`, `CardPlayer`, `AgentSpec` (TOML), boucle de match, sources de mondes | Point d'extension des bots. `worlds.rs` contient un client sidecar HTTP optionnel (voir portabilité). |
| `colver-core/src/{bid,dmc,belief,playgen}/` | observations, réseaux, inférence CPU | Inférence seulement : les modules d'entraînement déclarés sont absents (voir constats). |
| `colver-py/` + `python/colver/` | extension PyO3, API Python typée, téléchargement et chargement de modèles | Adaptateur pour scripts et backend. PyO3 et NumPy restent dans l'adaptateur. |
| `colver-wasm/` | binding `wasm-bindgen` (réseau d'enchères, oracle) | Adaptateur distinct ; ne prouve rien pour Android natif. |
| `colver-core/src/bin/` (69 fichiers), `scripts/`, `arena/` | exécutables, exports, évaluations, specs TOML de bots | Outils de recherche, pas une API de partie versionnée. |
| `docs/` | architecture, agents, règles historiques, benchs, recherche, fiches de modèles, documents du fork | Voir la hiérarchie des sources dans `AGENTS.md`. |

Le workspace compte trois membres Cargo : `colver-core`, `colver-py`, `colver-wasm`. Features de
`colver-core` : `default = ["rand"]`, `parallel` (Rayon), `playgen_gpu`, `dmc_train`,
`gpu_server` (Candle, avec CUDA activé sur `candle-core`), plus des features de mesure.

### Contrats et formats en place

- **Vérifié :** carte = `couleur × 8 + rang` sur 32 identités (`CardSet` bitset) ; sièges
  `0=N, 1=E, 2=S, 3=O`, équipes `s % 2`.
- **Vérifié :** `GameState` est `Copy`, **84 octets** mesurés (longueur de `get_state_bytes()`,
  qui copie `size_of::<GameState>()` octets) pour un plafond de 96 vérifié à la compilation
  (`engine/state.rs:126`). `Phase` vaut `Bidding`, `Playing` ou `Done`.
- **Vérifié :** 43 actions d'enchères (passe, 36 enchères couleur de 80 à 160, quatre capots,
  coinche, surcoinche) ; `legal_actions()` renvoie un masque `u64`. La cible maison (69 actions
  avec TA/SA et générale) n'y tient plus.
- **Vérifié :** `Contract` porte une couleur parmi quatre, une valeur codée (`25` pour capot,
  présenté comme 250), l'équipe et le multiplicateur.
- **Vérifié :** les observations ML existent en plusieurs dimensions (enchères 108/110/113/117,
  DMC 411/415, croyances 304/330/380) ; l'inférence déduit parfois la version de la taille du
  fichier de poids.
- **À vérifier par tests :** round-trips des anciens checkpoints et des exports `scripts/export/`.
  Rien ne les exerce aujourd'hui, et aucun poids n'est présent localement.

## Constats techniques

1. **Code d'entraînement absent (vérifié).** `bid/mod.rs`, `dmc/mod.rs`, `belief/mod.rs` et
   `playgen/mod.rs` déclarent `bid_candle`, `bumblebid_candle`, `dmc_candle`, `gpu_rollout`,
   `belief_candle`, `playgen::model` et `playgen::gpu`, mais ces fichiers n'existent pas, pas plus
   que les binaires `train_*` déclarés dans `Cargo.toml`. `dmc_train`, `playgen_gpu` et
   `gpu_server` ne compilent donc pas (commentaire ajouté dans `colver-core/Cargo.toml` par T-003).
   Le dépôt livre l'inférence, pas l'entraînement.
2. **Pas de validation des actions en release (vérifié).** `GameState::step` (`engine/game.rs`)
   délègue sans contrôle ; les vérifications d'`apply_bid` et `apply_play` sont des
   `debug_assert!`. `Env.step` côté Python ne vérifie rien, et `step` sur une donne terminée fait
   `panic!`. Une action illégale corrompt l'état. La couche session (SES-02, test T12 du cahier)
   devra porter toute la validation.
3. **CI active sur le fork (vérifié, T-002).** Les jobs étaient gardés par
   `if: github.repository == 'Avo-k/colver'`. Le workflow est renommé
   `.github/workflows/ci.yml`, sans garde, et ajoute l'étape
   `cargo check -p colver-core --lib --no-default-features`. `publish.yml` reste volontairement
   inerte. PR #1 et PR #2 : jobs Rust et wheel verts sur Linux x86_64.
4. **Bibliothèque compilable sans feature par défaut (vérifié, T-003).** `suit_perm.rs` utilisait
   `rand::Rng` hors feature `rand` ; quatre fonctions d'augmentation sont désormais derrière
   `#[cfg(feature = "rand")]`. `cargo check -p colver-core --lib --no-default-features` passe et
   `cargo tree -p colver-core --no-default-features` ne liste aucune dépendance. Les binaires
   d'outillage (45 sur 68) et les tests gardent leur dépendance à `rand`.
5. **Non-régression `upstream_legacy` (vérifié, T-004).** `colver-core/tests/legacy_corpus.rs`
   fige 1 000 donnes à enchères aléatoires légales, 300 donnes heuristiques complètes et 12 donnes
   résolues par le solveur DD (× 4 atouts) dans `tests/fixtures/legacy_corpus.txt`. Les douze
   branches du barème sont couvertes. Deux mutations volontaires (multiplicateur de surcoinche,
   obligation de sous-couper) font échouer respectivement 63 et 125 lignes.

## Composants réutilisables et travaux nécessaires

### Réutilisables en principe

1. **Cartes et primitives bitset**, avec une table de conversion explicite si l'interprétation des
   indices change.
2. **Jeu de la carte** : légalité, résolution du pli, historique, faits et déductions, solveur.
   Les règles profilées s'ajoutent au niveau des politiques.
3. **Agents** : `Player`/`AgentSpec`, heuristiques, IS-DD, chargement des poids Rust. Les agents
   heuristiques et de recherche CPU forment le socle P0.
4. **Adaptateurs** : PyO3 et WASM servent de précédents, sans exposer l'état complet aux joueurs.
5. **Arène et harness** : binaire `arena`, specs TOML, outils de replay.

### Modifications nécessaires (lots 1 et suivants)

- Un profil de règles effectif, référencé par un identifiant compact (l'état brut est copié par
  `colver-py`, le `Ruleset` complet ne tient pas dans `GameState`).
- Un contrat élargi (TA, SA, générale) qui préserve la sémantique `upstream_legacy`.
- Un score détaillé versionné : points bruts, réussite, multiplicateur, annonces, belote, match.
- Un encodage d'enchères au-delà de 64 actions, sans déplacer implicitement les anciens indices.
- Des schémas versionnés (règles, actions, observations, modèles) et une migration explicite des
  anciens poids.
- Une crate de session (`colver-session`) : validation, vues filtrées, événements, snapshots.

## Baseline compilation et tests

### Environnement

| Élément | Valeur |
|---|---|
| Révision | `3360204` (`master`) |
| Machine | Apple M4 Pro, 12 cœurs, 24 Go, macOS 27.2.1 (Darwin arm64) |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, toolchain `stable-aarch64-apple-darwin` (rustup Homebrew, keg-only : préfixer `PATH=/opt/homebrew/opt/rustup/bin:$PATH`) |
| Python | 3.13.5 (pyenv) pour le venv du binding ; Maturin via `pip install -e .` |

### Résultats

| Commande | Résultat |
|---|---|
| `cargo test -p colver-core` | **383 passés, 0 échoué, 53 ignorés** (52 tests et un doctest). Bibliothèque : 382 passés, 52 ignorés, 211 s ; `legacy_corpus` : 1 passé, 5,2 s ; doctest : 1 ignoré. Environ 4 min hors compilation. |
| `cargo test -p colver-core --test legacy_corpus` | 1 passé, 5,2 s en debug. |
| `cargo check --workspace` | Réussi. |
| `cargo check -p colver-core --lib --no-default-features` | Réussi. |
| `cargo test -p colver-core --release --lib -- --ignored --skip playgen --skip hand_class` | **41 passés, 0 échoué** en 3,57 s (voir tests ignorés). |
| `cargo run -p colver-core --bin bench --release` | Réussi ; mesures ci-dessous. |
| `python3.13 -m venv .venv && .venv/bin/pip install -e .` | Réussi : wheel editable `colver 0.11.1`, abi3 Python ≥ 3.10. `.venv` est ignoré par git. |
| Smoke Python (skill `baseline-moteur`) | Réussi : deux `Env.deal(dealer=1, seed=35)` ont les mêmes mains, phase 0. |
| `cargo build -p colver-py` | Échec d'édition de liens sur macOS (symboles Python non résolus) : passer par Maturin, qui fournit les paramètres de liaison. |
| CI GitHub (PR #2, Linux x86_64) | Job Rust vert, 383/0/53, `legacy_corpus_is_unchanged ... ok` ; job wheel vert. |

Avertissements non bloquants : `unexpected cfg condition value: tch_train` dans `bid/mod.rs`,
imports, variables et champs inutilisés, profil du membre wasm ignoré au niveau workspace.

### Tests ignorés

`cargo test -p colver-core -- --ignored --list` liste 53 entrées. Le code contient 55 attributs
`#[ignore]` : trois tests sont derrière `#[cfg(feature = "parallel")]`, non compilés par défaut.

| Catégorie | Nombre | Tests | Raison | Statut |
|---|---:|---|---|---|
| Recherche et croyances | 41 | `search::determinize` 8, `search::mcts` 8, `search::is_dd` 5, `search::naive_ismcts` 4, `search::smart_ismcts` 4, `belief::card_beliefs` 10, `belief::belief_state` 2 | Non documentée, sauf `belief_state` (« uses RNG »). Probablement la lenteur en debug. | **Vérifié :** les 41 passent en release en 3,57 s. Candidats à une réactivation (en release ou avec budget réduit) : hors périmètre T-001. |
| `hand_class` | 3 | bijection sur l'espace complet des mains | Documentée : test long, à lancer avec `--release --ignored`. | Non exécuté ici. |
| `playgen` | 8 | `playgen::infer` 6, `playgen::tokens` 2 | Documentée : variables `COLVER_PLAYGEN_BIN` / `COLVER_GAMES`, modèles et données absents. | Non exécutable sans poids. |
| Doctest | 1 | `agent/mod.rs`, ligne 20 | Exemple de documentation non compilé. | — |
| Feature `parallel` | 3 | `is_dd::test_parallel_returns_legal_action`, `is_dd::test_parallel_matches_sequential`, `smart_ismcts::test_parallel_returns_legal_action` | Non compilés sans `--features parallel`. | Hors du décompte de 53. |

### Benchmark

Binaire `bench`, build release, machine au repos, 1 000 000 de rollouts par ligne :

| Charge | `3360204` | Audit v1 (`244e842`, même Mac) |
|---|---:|---:|
| Rollouts phase de jeu | **1 302 775/s** (768 ns) | 1 260 215/s (794 ns) |
| Donne complète, enchères aléatoires | **813 317/s** (1 230 ns) | 836 256/s (1 196 ns) |
| Donne complète, enchères heuristiques | **779 273/s** (1 283 ns) | 791 800/s (1 263 ns) |
| Donne complète, enchères et jeu heuristiques | **847 537/s** (1 180 ns) | 918 570/s (1 089 ns) |

Le code de jeu n'a pas changé entre les deux révisions : les écarts (−8 % à +3 %) donnent l'ordre
de grandeur du bruit de mesure sur cette machine. Un changement de `GameState`, `play` ou `search`
doit dépasser nettement ce bruit, ou être mesuré en plusieurs passes, pour être attribué au code.
Ces chiffres ne se comparent pas aux valeurs historiques des docs upstream, produites sur d'autres
machines.

### Rejouer la baseline

La procédure complète est dans la skill `baseline-moteur` (`.agents/skills/baseline-moteur/`) :

```bash
export PATH=/opt/homebrew/opt/rustup/bin:$PATH
rustc --version && cargo --version
cargo check --workspace
cargo test -p colver-core                       # 383 passés, 53 ignorés
cargo run -p colver-core --bin bench --release
python3.13 -m venv .venv && .venv/bin/pip install -e .
.venv/bin/python -c "import colver; a=colver.Env.deal(dealer=1, seed=35); b=colver.Env.deal(dealer=1, seed=35); assert a.get_hands()==b.get_hands(); print('donne seedée reproductible', a.phase())"
```

Ne télécharger aucun poids et ne lancer aucune campagne longue pour rejouer la baseline.

## Entraînement et inférence

### Constats vérifiés

- L'inférence DMC, enchères, croyances et playgen est en Rust, CPU. Les poids se chargent depuis
  des chemins de fichiers (`std::fs`) ; l'API Python fournit aussi des helpers de téléchargement
  et de cache, hors du moteur.
- Les poids et données ne sont pas dans le dépôt ; les specs TOML référencent des chemins externes.
- Le code d'entraînement est absent (constat 1). Les entraînements de 35M/50M/75M étapes cités par
  les docs ne sont pas reproductibles depuis ce dépôt.

### Implications

L'entraînement maison (lot ML) ne consiste pas à adapter le pipeline d'origine : il faut le
reconstruire (Candle CPU/Metal, ou PyTorch hors du moteur) ou obtenir le code de l'auteur. C'est
une raison de garder le neuronal en P1. Toute modification des coups légaux ou du barème périme les
valeurs DD, pools pré-résolus, couches de score et modèles entraînés sous l'ancienne règle.

L'inférence doit accepter des poids fournis par l'hôte, avec un manifeste (commit moteur, schéma,
profil, hash, métriques, licence), et ne jamais télécharger de modèle depuis le moteur. Metal pour
Candle et ROCm sous Windows ne sont pas vérifiés.

## Contraintes de portabilité Android

### Vérifié

- Le cœur est une crate séparée de PyO3 et de wasm-bindgen.
- `cargo check -p colver-core --lib --no-default-features` passe, sans aucune dépendance externe.
- `worlds.rs` (feature `rand`) contient un client sidecar HTTP écrit sur `std::net::TcpStream`,
  sans crate HTTP. Il n'est utilisé que si une spec d'agent le configure, mais il est compilé dans
  le chemin de jeu dès que `rand` est actif.
- Rayon est optionnel (`parallel`) ; `colver-py` l'active.

### Hypothèses à confirmer par compilation cible

- **Isolation réseau :** sortir le client sidecar de la feature `rand` (feature ou crate
  d'adaptation dédiée) pour que le chemin de jeu ne contienne aucun code réseau.
- **Chargement des poids :** offrir une API de chargement en mémoire, fournie par l'hôte.
- **Parallélisme :** coût de Rayon sur Android, annulation de recherche, budget de latence ; bots
  hors du thread UI.
- **Cible native :** aucune build `aarch64-linux-android`, NDK, UniFFI/JNI ni mesure sur appareil
  n'a été faite. WASM ne remplace pas cette validation.

## Décisions fonctionnelles

Les questions R01–R12 de la première version sont résolues ou reprises ailleurs :

- R01–R11 (profils, barèmes TA/SA, générale, réussite, coinche, annonces, belote, chute, fin de
  match) : tranchées dans [docs/rules/house-rules.md](rules/house-rules.md), arbitrages ARB-01 à
  ARB-13 au §9, fixtures S01–S25, avec la politique de repli du §1.1. Les choix marqués ⚠ au §9
  restent à relire par le propriétaire.
- R12 (refus des actions illégales) : le cahier fixe la règle (une action illégale ne change ni
  l'état ni le score, test T12) ; elle sera portée par SES-02.

## Guides d'agents

La proposition de la première version (un `AGENTS.md` par crate et quatre skills) a été
simplifiée :

- `AGENTS.md` à la racine, importé par `CLAUDE.md` : sources de vérité, règles non négociables,
  commandes vérifiées, carte du dépôt, compte rendu attendu.
- Cinq skills dans `.agents/skills/` : `regle-maison`, `baseline-moteur`, `contrat-session`,
  `schemas-ml`, `portabilite`.
- Pas d'`AGENTS.md` enfant pour l'instant : à créer seulement si une zone accumule des exceptions
  locales.

## Prochain changement

Le lot 0 est terminé avec T-001. La suite est le lot 1 (SES-01, crate `colver-session`), après
décision sur le périmètre et le calendrier (estimation des tickets supérieure au budget, voir
[docs/tickets.md](tickets.md)).

## Limites

- Lecture du code statique et ciblée. Formats binaires, poids, parités CPU et round-trips de
  checkpoints non exercés.
- Tests `hand_class` (longs) et `playgen` (sans poids) non exécutés ; tests `parallel` non compilés
  dans la baseline par défaut.
- Aucune vérification Metal, Windows/ROCm, Android/NDK, ni performance sur appareil mobile.
- Aucune règle n'est tranchée par ce rapport ; les règles vivent dans `docs/rules/house-rules.md`.
