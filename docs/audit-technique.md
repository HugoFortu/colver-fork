# Audit technique ENG-00 — Colver fork

**État :** audit initial, à valider avant tout lot fonctionnel  
**Révision inspectée :** `244e842147296ff8349f8653276a6fa73c779e73` (`master`, `origin/master`)  
**Date de l’audit :** 21 décembre 2026

## Portée et méthode

Le cahier des charges `cahier-des-charges-technique-belote.md` a été lu intégralement. Cet audit reste limité à ENG-00 : lecture du dépôt, identification des points d’intégration, tentative de baseline documentée et proposition de structure documentaire. Aucun fichier de logique métier n’a été modifié et aucun entraînement n’a été lancé.

Les éléments marqués **Vérifié** proviennent du dépôt ou d’une commande exécutée. Les éléments marqués **Hypothèse / à confirmer** sont des conclusions de portabilité, des propositions d’architecture ou des limites qu’une compilation effective doit encore vérifier.

## Résumé

Le dépôt est un moteur Rust de belote contrée déjà très fourni, et non un squelette de moteur. Il comprend un cœur de règles/simulation, recherche et solveur, agents, plusieurs familles de réseaux, bindings PyO3 et WASM, outils de benchmark/entraînement et un paquet Python qui inclut aussi un site FastAPI. Les bons points de réutilisation sont le moteur de plis, solveur, agents et inférence CPU en Rust, les interfaces `Player`/`AgentSpec`, ainsi que les structures bitset et l’arène.

Le modèle de règles actuel ne représente pas encore les profils demandés : quatre couleurs seulement, enchères 43-voies, contrat points/capot, score et observations conçus pour la contrée. La générale, TA/SA et les choix de règles par profil impliqueraient des évolutions transversales du moteur, des actions légales, du score et des modèles/schémas ML. Ces changements sont hors ENG-00.

La compilation et les tests n’ont pas pu être exécutés : `cargo` et `rustc` sont absents du PATH (`command not found`). La baseline reste donc incomplète et doit être rejouée avec Rust stable installé avant de considérer ENG-00 terminé. Le dépôt ne contient pas d’`AGENTS.md` actuellement.

## État du dépôt et architecture réelle

### Provenance et environnement

- **Vérifié :** remote `origin` = `git@github.com:HugoFortu/colver-fork.git`; branche locale `master` suit `origin/master`.
- **Vérifié :** HEAD `244e842147296ff8349f8653276a6fa73c779e73`.
- **Vérifié :** arbre de travail contient un fichier non suivi préexistant `cahier-des-charges-technique-belote.md`. L’audit ne l’a pas modifié.
- **Vérifié :** environnement d’audit macOS 27.2.1 / Darwin arm64. `rustc 1.100.1 (20ddd0171 2026-11-25)` et `cargo 1.100.1 (3acc79c0c 2026-11-05)`, toolchain `stable-aarch64-apple-darwin`. Homebrew installe rustup comme formule keg-only; `/opt/homebrew/opt/rustup/bin` a été ajouté au PATH zsh. `uv` et `maturin` ne sont pas trouvés dans le PATH inspecté.
- **Vérifié :** `LICENSE` existe; les manifests Cargo et `pyproject.toml` déclarent MIT pour le code/package. Les licences des modèles téléchargés et des actifs restent à contrôler séparément avant redistribution.

### Structure observée

| Zone | Contenu observé | Rôle / réutilisation |
|---|---|---|
| `colver-core/src/engine/` | `card`, `state`, `bidding`, `play`, `trick`, `scoring`, `game`, `cfn` | Primitives, état, enchères, légalité et transitions de jeu, score, import/export CFN. Base forte à conserver, mais les règles fixes demandent des adaptations avant variantes. |
| `colver-core/src/search/` | solveur double-dummy, déterminisation, MCTS, IS-MCTS, IS-DD, rollout | Réutilisable sous réserve de faire évoluer les hypothèses contrat/score/atout et les objectifs. Le solveur voit les quatre mains et ne doit pas servir directement comme agent à information cachée. |
| `colver-core/src/agent/`, `game_loop.rs`, `worlds.rs` | `Player`, `BidPolicy`, `CardPlayer`, `AgentSpec`, composition des stratégies et source de mondes | Bon point d’extension pour bots et orchestration. `AgentSpec` dépend aujourd’hui de chemins/modèles et comporte une option sidecar HTTP. |
| `colver-core/src/{bid,dmc,belief,playgen}/` | observation et réseaux enchères, DMC, croyances et génération de mondes; modules Candle d’entraînement | Pipeline ML Rust intégré au workspace. Distinguer davantage entraînement et inférence portable; préserver/versionner les encodages existants. |
| `colver-py/` + `python/colver/` | extension PyO3, API Python typée, téléchargement/chargement de modèles, wrappers | Adaptateur utile pour scripts et backend futur. PyO3 et NumPy sont dans la crate/paquet d’adaptation, pas une dépendance directe déclarée par `colver-core`. |
| `colver-wasm/` | binding `wasm-bindgen` pour bid net/oracle | Preuve d’un adaptateur distinct déjà présent; ne prouve pas une compatibilité Android native. |
| `colver-core/src/bin/`, `scripts/`, `arena/` | nombreux exécutables, exports, évaluations et configs TOML de bots | Outils de recherche/expériences. Ils ne constituent pas une API de partie versionnée ou une intégration backend/mobile. |
| `docs/` | architecture, agents, règles, benchs, enquêtes de règles et cartes de modèles | Documentation existante détaillée, parfois orientée état de recherche précis; à garder cohérente avec l’audit et les décisions produit. |
| `python/colver/web/` (mentionné dans le README/docs; la liste des fichiers a été échantillonnée) | site FastAPI/WebSocket, sessions et SQLite selon documentation | Produit upstream distinct du périmètre moteur du nouveau dépôt applicatif. Ne pas importer cette couche dans le cœur. |

Le workspace racine contient trois membres Cargo : `colver-core`, `colver-py`, `colver-wasm`. Le core est une crate bibliothèque avec de nombreux binaires auto-détectés. Ses features incluent `rand`, `parallel`, `playgen_gpu`, `dmc_train`, `gpu_server`, ainsi que des features de mesure/ablation. Les dépendances Candle CUDA sont optionnelles au niveau du manifeste, et le module d’entraînement est associé à `dmc_train`.

### Contrats et formats actuellement en place

- **Vérifié :** une carte est codée sur 32 identités (`CardSet` bitset); les sièges internes sont `0=N, 1=E, 2=S, 3=W`, avec équipes opposées.
- **Vérifié :** `GameState` est une structure compacte `Copy`; `Phase` a trois valeurs `Bidding`, `Playing`, `Done`.
- **Vérifié :** les enchères occupent 43 actions : passe, 36 enchères couleur (80–160 par dizaines), quatre capots, coinche et surcoinche. `legal_bids` calcule le masque légal.
- **Vérifié :** le type de contrat expose une couleur parmi quatre, une valeur codée (dont `25` pour capot), équipe et multiplicateur de coinche. Le commentaire de `Contract` présente `250` comme valeur capot.
- **Vérifié :** les observations ML ont plusieurs versions/dimensions. Le README et le code documentent notamment enchères 108/110/113/117, DMC 411/415 et croyances 304/330/380; l’inférence tente parfois l’auto-détection par taille de fichier.
- **Vérifié :** les actions de jeu sont des indices de carte 0–31; les actions d’enchères sont des indices ML 0–42. Le README indique que les masques d’actions légales restreignent les choix de modèles.
- **À vérifier par tests :** stabilité exacte des formats, comportement des vieux checkpoints, et compatibilité des exports de `scripts/export/` avec chaque runtime actif. Le code confirme la présence de plusieurs variantes; cet audit statique n’a pas exercé les round-trips.

## Composants réutilisables et travaux nécessaires

### Réutilisables en principe

1. **Cartes et primitives bitset** : représentation compacte, opérations sur les mains, identités de carte; conserver les indices upstream si une table de conversion explicite isole leur interprétation.
2. **Jeu de la carte** : légalité, résolution d’un pli, historique, faits/déductions et solveur. À garder comme moteur commun, avec les règles profilées apportées au niveau des politiques plutôt que par des branches dispersées.
3. **Agents** : `Player`/`AgentSpec`, agents heuristiques et recherche, IS-DD, DMC et chargement des poids Rust. Le fallback heuristique et les agents CPU constituent le meilleur socle P0.
4. **Bindings/adaptateurs** : PyO3 et WASM existent. Les utiliser comme précédents, sans exposer l’état complet dans une future API destinée aux joueurs.
5. **Harness et arène** : binaire `arena`, configs bot TOML, scripts d’évaluation et outils de replay. Adaptables à une évaluation par profil après définition des règles.

### Modifications probablement nécessaires (hors lot ENG-00)

- Introduire un type/version de règles effectives et isoler valeurs/forces, obligations de jeu, enchères, annonces, score et fin de partie par profil.
- Élargir le contrat au-delà couleur + points/capot pour TA, SA et générale, tout en préservant les sémantiques `upstream_legacy`.
- Séparer les points bruts, la réussite, le transfert/multiplicateur et le score de match; expose un détail de score versionné.
- Revoir l’encodage enchères 43 actions avant d’ajouter les actions ciblées par le cahier (69 actions envisagées sous conditions), sans déplacer les anciens indices implicitement.
- Versionner les schémas de règles, actions, observations et modèles; exiger des fixtures/chiffres et une migration ou auto-détection explicite pour les anciens poids.
- Définir les vues/événements filtrés de siège et un contrat de session réutilisable indépendamment de transport et de stockage.

## Baseline compilation et tests

Les commandes demandées/documentées ont été tentées dans l’environnement courant :

| Commande | Résultat observé |
|---|---|
| `PATH=/opt/homebrew/opt/rustup/bin:$PATH cargo test -p colver-core` | Réussi : **382 passés, 0 échoué, 52 ignorés**, 0 mesuré, tests dans **241,51 s**. Les binaires annexes et doctests terminent aussi; un doctest est ignoré. |
| `PATH=/opt/homebrew/opt/rustup/bin:$PATH cargo run -p colver-core --bin bench --release` | Réussi, build release en 8,39 s; mesures ci-dessous. |
| `PATH=/opt/homebrew/opt/rustup/bin:$PATH cargo build -p colver-py` | Échec d’édition de liens macOS (code 101) après compilation des sources et dépendances : symboles Python tels que `__Py_IncRef` / `__Py_NoneStruct` non résolus. Un build via Maturin ci-dessous réussit; le build Cargo direct seul n’est donc pas le chemin de packaging approprié dans cet environnement. |
| `python3.13 -m venv /private/tmp/colver-audit-venv`; `pip install -e .` dans ce venv | Réussi via Maturin : wheel editable `colver-0.11.1-cp310-abi3-macosx_11_0_arm64.whl`, installée avec ses dépendances Python. |
| Smoke test Python seedé | Réussi : deux `Env.deal(dealer=1, seed=35)` ont les mêmes mains; quatre passes d’enchères font passer de `phase=0` aux quatre sièges à `phase=2`, `is_terminal=True`. |

Le premier essai des commandes Cargo sans préfixe PATH échouait parce que la formule rustup Homebrew est keg-only. Avec le PATH explicite, le core compile et les tests passent. Cargo a ensuite pu télécharger les crates après autorisation d’accès réseau. La suite produit des avertissements non bloquants, notamment `unexpected cfg condition value: tch_train` dans `bid/mod.rs`, imports/variables/champs inutilisés, et le warning Cargo sur le profil du membre wasm ignoré au niveau workspace. Le binding se construit bien avec la voie `pip install -e .` déclarée dans `pyproject.toml`; le build Cargo direct n’a pas les paramètres de liaison gérés par Maturin.

Les mesures suivantes sont celles de la machine auditée (macOS 27.2.1, architecture ARM64; modèle exact non mesuré), en build `release` :

| Charge du binaire `bench` | Résultat observé |
|---|---:|
| Rollouts phase de jeu | 1 000 000 en 793,52 ms; **1 260 215/s**; 794 ns/rollout |
| Donne complète, enchères aléatoires | 1 000 000 en 1,196 s; **836 256/s**; 1 196 ns/rollout |
| Donne complète, enchères heuristiques | 1 000 000 en 1,263 s; **791 800/s**; 1 263 ns/rollout |
| Donne complète, enchères et jeu heuristiques | 1 000 000 en 1,089 s; **918 570/s**; 1 089 ns/rollout |

Ces résultats sont spécifiques à ce Mac, à cette version de Rust et à l’état de charge au moment de la mesure. Ils ne sont pas directement comparables aux valeurs historiques des docs, qui ont été produites sur d’autres machines/configurations.

### Reprise nécessaire pour une baseline reproductible

Les commandes de baseline exécutées avec succès (le préfixe rend rustup visible dans les shells d’exécution actuels) :

```bash
rustc --version
cargo --version
cargo test -p colver-core
cargo run -p colver-core --bin bench --release
```

Puis, si les prérequis locaux existent, installer les bindings selon la procédure README/`uv`, exécuter un petit scénario Python à seed fixe et noter OS/architecture, versions, modèle et actions. Ne pas télécharger de poids ou lancer de campagne longue dans ENG-00 sans nécessité explicite; les poids ne sont pas présents dans le listing d’artefacts inspecté.

**Bindings vérifiés via Maturin :** `python3` actif dans le shell reste Python 3.9.6 via pyenv, et la version `3.12` déclarée par `.python-version` n’est pas installée. Le système dispose de Python 3.13.7 via Homebrew; un venv temporaire hors dépôt a été créé sous `/private/tmp/colver-audit-venv`. L’installation editable de la racine a construit la wheel abi3 Python 3.10+ avec Maturin, puis l’import et le scénario seedé ont réussi. L’environnement temporaire n’ajoute aucun fichier au dépôt. Le smoke test couvre une donne déterministe et une donne annulée par quatre passes; il ne constitue pas un test de partie complète ni un chargement de poids neuronaux.

## Entraînement et inférence

### Constats vérifiés

- Le dépôt possède des environnements de training/replay, réseaux Candle, binaires `train_*`, outils de génération/enrichissement de jeux, évaluations et scripts d’export XGBoost/DMC. Les binaires d’entraînement demandent le feature `dmc_train`.
- Les réseaux d’inférence DMC, enchères, croyances et playgen ont des chemins Rust; les docs décrivent DMC/Bid comme inférence CPU en Rust pur. Les poids sont chargés à partir de chemins (`std::fs` dans les loaders) et les APIs Python fournissent aussi des helpers de téléchargement/cache.
- Les données/checkpoints ne sont pas inclus dans le listing du dépôt; des README de modèles sont présents sous `docs/hf/` et les configs TOML référencent des chemins de poids externes.
- Candle CUDA est activé dans la dépendance `candle-core` optionnelle. Les features de GPU/serveur sont distinctes du défaut, mais le code d’entraînement et les dépendances CUDA ne sont pas encore démontrés compilables sur ARM Android.
- Les docs rapportent des entraînements antérieurs de 35M/50M/75M étapes et divers résultats. Ce sont des informations écrites dans les docs/README, non des runs reproduits pendant cet audit.

### Implications

Pour ENG-01/AI-01, garder l’entraînement hors du chemin normal de compilation, formaliser un format d’export lisible par l’inférence CPU Rust et fournir un manifeste (commit moteur, schéma, profils, hash, métriques, licence). L’inférence doit accepter les poids fournis par l’hôte et ne pas télécharger implicitement de modèles depuis le moteur. Parité logits/actions entre format d’entraînement et export reste à mesurer.

Avant toute campagne longue, il faudra trancher R01–R11 nécessaires au profil entraîné, mesurer une courte référence sur Mac/PC, établir baseline heuristique/recherche et séparer seeds train/validation. La disponibilité réelle de Metal pour Candle et de ROCm pour la configuration Windows indiquée par le cahier n’est pas vérifiée ici; les noms de backends et capacités doivent être confirmés sur chaque machine et version.

## Contraintes de portabilité Android

### Vérifié dans le dépôt

- Le cœur est une crate Rust séparée de PyO3 et wasm-bindgen; l’adaptateur Android peut donc être une cible distincte sans incorporer Python.
- Le chemin d’inférence des réseaux DMC/Bid/croyances est en Rust. Le chargement standard des poids se fait par fichier local.
- Il existe une intégration réseau facultative dans `colver-core/src/worlds.rs` pour interroger un sidecar HTTP, accessible avec les stratégies IS-DD/`rand`; le README indique également un mode de génération de mondes playgen CPU local et un repli uniforme.
- Recherche parallèle utilise Rayon via feature optionnelle `parallel`. Candle/CUDA, serveur HTTP, PyO3 et code WASM sont séparés au niveau des crates/features, même si `colver-py` active `parallel` sur le core.

### Hypothèses et risques à confirmer par compilation cible

- **Risque d’isolation :** `rand` semble tirer `worlds.rs`, qui inclut l’option sidecar HTTP. Le mode strict « core sans réseau » demandé devra probablement déplacer le client sidecar vers une feature/crate d’adaptation; vérifier toute dépendance réseau/transitive et le code réellement compilé par feature.
- **Fichiers/modèles :** l’inférence CPU Rust n’est pas sans I/O au chargement : elle attend actuellement un chemin/lecteur de modèle. Il faudra donner à l’hôte une API de chargement en mémoire ou conserver un chemin privé fourni par l’app, sans chemin serveur codé en dur.
- **Parallélisme :** vérifier la disponibilité et les coûts de Rayon/threads sur Android, ainsi que l’annulation de recherche et les budgets de latence. L’UI native devra invoquer les bots hors du thread UI.
- **CUDA/Metal :** garder `playgen_gpu`, `dmc_train`, `gpu_server` et PyO3 hors de la build mobile. La disponibilité Candle CPU et les features exactes doivent être validées en compilation croisée Android ARM64.
- **Compatibilité native globale :** aucune cible Android, NDK, UniFFI/JNI, APK ou benchmark mobile n’a été exécuté. WASM n’est pas un substitut à une validation `aarch64-linux-android`.

### Proposition de découpage

1. Un core de règles et inférence CPU compilable avec un jeu minimal de features, sans dépendance de transport.
2. Des adaptateurs indépendants : PyO3, WASM, sidecar/HTTP et futur Kotlin/JNI ou UniFFI.
3. Des features de recherche parallèle et d’entraînement activées uniquement par les cibles qui les utilisent.
4. Un chargement explicite des poids/ressources depuis l’hôte; aucune requête réseau ni téléchargement dans une décision de bot.
5. Plus tard, une vérification CI/locale sur Android ARM64 des builds core + agents retenus, puis mesure d’empreinte et de latence sur appareil.

## Décisions fonctionnelles à valider

Avant la conception définitive des types de règles, score ou schémas ML, le propriétaire doit arbitrer les décisions du cahier :

- **R01** : références exactes par profil et place de la sémantique historique Colver.
- **R02** : barèmes TA/SA, notamment différence coinche/contrée et conversions.
- **R03** : statut, enchère, entame et comptabilisation de la générale.
- **R04** : conditions de réussite du contrat et prise en compte des annonces/belote.
- **R05** : légalité coinche/surcoinche, multiplicateurs et assiette.
- **R06–R08** : choix, égalités, révélation des annonces et traitement belote-rebelote (dont TA).
- **R09** : chute, capot/générale annoncés ou réalisés, transferts, bonus et arrondis.
- **R10–R11** : fin de partie, égalités/donne annulée et variantes de belote classique.
- **R12** : politique numérique de refus des actions illégales et fautes non simulées.

Il est recommandé d’arbitrer en priorité R01–R05 (modèle de règles et scoring), puis R06–R11 (annonces et cas de résultat), avant ENG-01/ENG-05 et tout gel d’encodage ou entraînement long. Il ne faut pas transformer ces propositions du cahier en comportements implicites du moteur.

## Proposition d’organisation future `AGENTS.md` et `SKILL.md`

L’objectif est de donner des règles locales aux bons périmètres, pas de recopier le cahier entier dans chaque fichier. Le dépôt est un monorepo Rust/Python avec beaucoup de binaires et de docs, donc la hiérarchie proposée est :

```text
AGENTS.md                         # racine: workflow global, ENG-00/validation, commandes confirmées
colver-core/AGENTS.md             # règles de core, features, tests et compatibilité des schémas
colver-py/AGENTS.md                # PyO3, API Python, ABI/wheels, tests bindings
colver-wasm/AGENTS.md              # wasm-bindgen et cible browser
python/colver/AGENTS.md            # paquet, modèles, web si ce périmètre reste dans le fork
scripts/AGENTS.md                  # exports, jeux de données, entraînement/évaluation
docs/AGENTS.md                     # conventions d’audit, règles et versionnage documentaire
.agents/skills/rust-core/SKILL.md  # procédure d’évolution règles + fixtures + tests ciblés
.agents/skills/ml-pipeline/SKILL.md# reproductibilité, checkpoints, exports et évaluation courte
.agents/skills/python-bindings/SKILL.md # wheel, round-trip et smoke test Python
.agents/skills/portability/SKILL.md# vérification features/targets Android sans commencer OFF-01
```

**Hypothèse à confirmer :** la profondeur de ciblage par `AGENTS.md` proposée suit les zones réelles, mais on peut éviter certains fichiers enfants si la maintenance devient redondante. En particulier, `python/colver/web/` est upstream et pourrait être retiré du fork applicatif; ne lui affecter un guide autonome que si la décision de périmètre le conserve. Tout fichier `AGENTS.md` enfant doit contenir seulement ses exceptions locales et pointer vers les décisions partagées (`docs/rules/decisions.md`, une fois créé).

Les skills devraient être des procédures activables par tâche, pas des sources de vérité sur les règles. Garder les règles validées dans `docs/rules/decisions.md`, les schémas/fixtures auprès des tests concernés et les commandes réelles dans les guides. Un `CLAUDE.md` éventuel peut renvoyer à la même politique racine au lieu de dupliquer le contenu.

## Proposition du premier petit changement après validation

Avant d’étendre le moteur, établir la baseline reproductible bloquée par l’absence de Rust : installer/activer Rust stable sur la machine de développement, relancer tests et benchmark documentés, construire les bindings et capturer un smoke test seedé si les dépendances locales le permettent. Ensuite, le premier changement de code devrait être un test de caractérisation non fonctionnel (fixtures d’actions/score/observation upstream) ou une documentation de schéma, choisi à partir des résultats de baseline; aucune règle nouvelle avant arbitrage.

## Limites de cet audit

- Les tests core, le benchmark release et le build/smoke test Python via Maturin ont réussi. Le build Cargo direct de PyO3 échoue à l’édition de liens macOS, mais le chemin de packaging documenté fonctionne.
- La lecture du code est statique et ciblée. Les formats binaires, dépendances transitoires, poids, licences modèles et parités CPU n’ont pas été exercés.
- Pas de compatibilité Mac Metal, Windows/ROCm, Android/NDK ou benchmark de performance vérifiée.
- Aucune décision FFB ou maison n’est prise par ce rapport; elles restent sujettes à validation produit.
