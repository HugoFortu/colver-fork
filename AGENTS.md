# AGENTS.md — colver-fork

Instructions pour les agents de développement (Codex, Claude Code) qui interviennent dans ce dépôt.
`CLAUDE.md` importe ce fichier : ne pas dupliquer son contenu ailleurs.

## Ce qu'est ce dépôt

Un fork de [Avo-k/colver](https://github.com/Avo-k/colver) (MIT) : moteur Rust de belote contrée,
recherche (solveur double-dummy, IS-DD, IS-MCTS), agents, réseaux neuronaux, bindings PyO3 et WASM.
Il devient le **moteur** d'une application de belote/coinche avec règles maison. Le backend, les
salons, le transport et l'application mobile vivent dans un autre dépôt (`belote-app`) et ne
doivent jamais réimplémenter une règle.

## Sources de vérité, par ordre de priorité

1. [docs/rules/house-rules.md](docs/rules/house-rules.md) — règles maison, politique de repli (§1.1), fixtures S01–S25, arbitrages ARB-01–ARB-13 (§9).
2. [cahier-des-charges-technique-belote.md](cahier-des-charges-technique-belote.md) — périmètre, architecture, lots.
3. [docs/analyse-ecarts-regles-maison.md](docs/analyse-ecarts-regles-maison.md) — écarts entre règles maison et code actuel.
4. [docs/tickets.md](docs/tickets.md) — découpage en tickets, dépendances, critères d'acceptation.
5. [docs/RULES.md](docs/RULES.md) — comportement **historique** de Colver, c'est-à-dire le profil `upstream_legacy`. Ce n'est pas la règle maison.
6. [docs/rules-survey/](docs/rules-survey/) — recherche documentaire sourcée. Utile pour argumenter, jamais normative.

En cas de contradiction entre ces documents, ou entre un document et le code : **s'arrêter et le signaler**, ne pas trancher seul.

## Règles non négociables

1. **Ne jamais trancher une règle métier en silence.** Si une règle de jeu ou de score manque ou laisse
   un doute, appliquer la **politique de repli** du §1.1 de `house-rules.md` : (1) les choix explicites et la
   cohérence interne du règlement maison, (2) la règle la plus commune d'après `docs/rules-survey/`,
   (3) les règles de Belote.com. Écrire la règle retenue et sa source dans `house-rules.md` (§9), et la
   signaler dans le compte rendu. Si même cette politique ne permet pas de conclure, s'arrêter et demander.
2. **`upstream_legacy` reste bit-identique.** Les tests existants de `colver-core` et le corpus
   `colver-core/tests/fixtures/legacy_corpus.txt` (test `legacy_corpus`) constituent sa suite de
   non-régression. Modifier la valeur attendue d'un test existant, ou régénérer le corpus, exige une
   justification écrite dans le compte rendu (bug distinct, référence).
3. **Un ticket à la fois**, le plus petit changement testable, sans réécriture opportuniste ni
   déplacement de modules upstream « pour faire propre ».
4. **Fixture d'abord** pour toute règle de légalité, d'enchère, d'annonce ou de score : écrire le test
   chiffré attendu avant le code.
5. **Information cachée.** Un agent ou une observation ne lit jamais les mains adverses. Le solveur
   double-dummy n'est qu'un oracle de simulation à l'intérieur d'une recherche sur mondes échantillonnés.
6. **Un barème, une seule fois.** Le score se calcule dans `engine/scoring.rs` (ou son successeur) et
   nulle part ailleurs — ni dans un agent, ni en Python, ni dans le backend.
7. **Toute modification des coups légaux ou du barème périme** les valeurs DD, pools pré-résolus,
   couches de score et modèles entraînés sous l'ancienne règle. Le dire explicitement dans le compte rendu.
8. **`GameState` reste `Copy` et ≤ 96 octets** (assert dans `engine/state.rs`). Toute donnée ajoutée
   doit tenir dans ce budget ou être justifiée par une mesure (`bench`).
9. **Le cœur reste sans réseau ni GPU pour jouer.** Pas de dépendance HTTP, Python, CUDA ou
   téléchargement de poids dans le chemin de jeu. Les poids sont fournis par l'hôte.
10. **Interdits sans demande explicite** : entraînement long (> 10 min), téléchargement de poids,
    `git push`, création de ressources cloud, ajout de dépendance non justifiée par une exigence.

## Commandes

Rust est installé via la formule Homebrew `rustup`, qui est keg-only : si `cargo` est introuvable,
préfixer par `PATH=/opt/homebrew/opt/rustup/bin:$PATH`.

| But | Commande | Remarques |
|---|---|---|
| Vérifier le workspace | `cargo check --workspace` | identique à la CI |
| Tests du moteur | `cargo test -p colver-core` | ~4 min, corpus compris ; baseline dans `docs/journal-technique.md` |
| Recherche sous tes règles | `cargo test -p colver-core --test house_search` | ~3 s ; 10 000 donnes `house_coinche` sans coup illégal (joueurs de règles, solveur, IS-DD), mondes compatibles avec la sous-coupe obligatoire |
| Arène appariée | `cargo run -p colver-core --bin arena --release -- paired house_coinche_p0 house_coinche_fallback --profile house_coinche --deals 1000` | ~2 min sur 12 fils ; mesure, pas un test : à consigner dans `docs/measurements/index.jsonl` |
| Fixtures de score | `cargo test -p colver-core --test score_fixtures` | < 1 s ; S01–S25 lues dans `house-rules.md`, chacune `#[ignore]` jusqu'à son ticket ; `-- --ignored` montre l'écart restant |
| Test ciblé | `cargo test -p colver-core <filtre>` | à préférer pendant le développement |
| Tests de la session | `cargo test -p colver-session` | ~20 s ; schéma JSON, conversion, match validé, vues et événements, snapshot et rejeu, bots (feature `bots`, par défaut), fuzzing |
| Corpus `upstream_legacy` | `cargo test -p colver-core --test legacy_corpus` | ~5 s ; 1 000 donnes aléatoires, 300 heuristiques, 12 solveur DD |
| Régénérer le corpus | `COLVER_REGEN_LEGACY_CORPUS=1 cargo test -p colver-core --test legacy_corpus` | **seulement** si le changement sous `upstream_legacy` est voulu et justifié |
| Benchmark | `cargo run -p colver-core --bin bench --release` | à lancer si `GameState`, `play` ou `search` change |
| Bindings Python | `python3.13 -m venv .venv && .venv/bin/pip install -e .` | via Maturin ; Python ≥ 3.10 |
| Tests Python de la session | `.venv/bin/pip install -e . pytest && .venv/bin/python -m pytest tests/test_session.py` | ~5 s ; liaison `colver.session` (SES-06), dont un test de concurrence qui exige une roue release |
| À éviter | `cargo build -p colver-py` | échoue à l'édition de liens sur macOS ; passer par Maturin |

Ne jamais annoncer un test comme réussi sans l'avoir exécuté. Si une commande ne peut pas tourner,
le dire et donner la sortie.

## Carte du dépôt

| Zone | Contenu |
|---|---|
| `colver-core/src/engine/` | cartes (bitset 32 bits), état, enchères, légalité, plis, score (`scoring.rs` : politiques de score, `DealOutcome` → `ScoreBreakdown`), CFN, profils de règles (`ruleset.rs` : `Ruleset`, empreinte, identifiant d'un octet dans `GameState`) |
| `colver-core/src/search/` | solveur DD, déterminisation, IS-DD, IS-MCTS |
| `colver-core/src/agent/`, `game_loop.rs`, `worlds.rs`, `arena.rs` | `Player`, `AgentSpec` (TOML, profils déclarés), position masquée, boucle de match, sources de mondes, arène appariée par profil |
| `colver-session/` | contrat de session : `Match` validé, vues filtrées, événements, snapshot et rejeu, bots (`Bot`), types lisibles, erreurs stables, conversion vers les indices du moteur ; exemples JSON de référence dans `schema/` |
| `colver-core/src/{bid,dmc,belief,playgen}/` | observations, réseaux, inférence CPU, entraînement (feature `dmc_train`) |
| `colver-py/`, `python/colver/` | bindings PyO3 et paquet Python ; `colver.session` expose le contrat de session (`colver-py/src/session.rs`, tests `tests/test_session.py`) |
| `colver-wasm/` | binding navigateur |
| `arena/` | specs TOML de bots et arène |
| `docs/` | règles, audit, analyses, recherche |

Conventions : sièges `0=N, 1=E, 2=S, 3=O`, joueur suivant `(s + 1) % 4`, équipes `s % 2`.
Carte = `couleur × 8 + rang`, rang `0=7 … 7=As`, couleurs `0=♠ 1=♥ 2=♦ 3=♣`. Enchères : 43 actions
(`engine/bidding.rs`). Tests en ligne (`#[cfg(test)]`) dans chaque module.

## Compte rendu attendu à la fin de chaque ticket

- ID du ticket et règles concernées (PLAY-xx, BID-xx, ANN-xx, Sxx, ARB-xx).
- Fichiers modifiés.
- Commandes exécutées et résultats réels (nombre de tests passés, ignorés, échoués).
- Effet sur `upstream_legacy`, sur les schémas d'actions/observations et sur les modèles existants.
- Ce qui reste à valider par le propriétaire.

Petits commits, historique upstream conservé, pas de push.

L'historique des choix techniques et de la baseline, ticket par ticket, est dans
[docs/journal-technique.md](docs/journal-technique.md) : le consulter au besoin et le compléter en
fin de ticket. Ce fichier-ci ne change pas d'un ticket à l'autre.

## Skills

Procédures détaillées, à charger selon la tâche (`.agents/skills/`, lien `.claude/skills/`) :

| Skill | Quand |
|---|---|
| `regle-maison` | implémenter ou modifier une règle (légalité, enchères, annonces, belote, score, fin de match) |
| `baseline-moteur` | établir ou comparer une baseline (tests, bench, smoke Python) |
| `contrat-session` | travailler sur `colver-session` : vues filtrées, événements, snapshots, erreurs |
| `schemas-ml` | toucher un encodage d'actions/observations, un modèle ou un pipeline d'entraînement |
| `portabilite` | vérifier features, dépendances et cibles (CPU sans CUDA, Android plus tard) |
