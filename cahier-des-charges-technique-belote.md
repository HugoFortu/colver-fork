# Cahier des charges technique — Belote & Coinche

**Version :** 0.3 — profils maison arbitrés, livraison progressive ; points résiduels ouverts  
**Échéance MVP :** 15 avril 2027, indicative : projet personnel, le périmètre prime sur la date (§12)  
**Public :** développeur du projet et assistants de développement (Codex, Claude Code)  
**Périmètre :** moteur Rust en priorité, entraînement des agents, contrats d'intégration et architecture cible de l'application.

## 1. Vision et périmètre

Créer une application Android de belote classique, coinche et contrée permettant à quatre joueurs, humains ou bots, de jouer ensemble à distance dans des salons privés. La priorité est la fiabilité des règles, la qualité des bots et la fluidité du jeu, sans fonctionnalités commerciales.

### 1.1 MVP obligatoire (P0)

- Moteur indépendant de toute UI, basé sur un fork de [Avo-k/colver](https://github.com/Avo-k/colver), sous réserve de conserver les mentions de licence.
- Belote classique et coinche/contrée ; quatre sièges fixes, deux équipes opposées ; paquet de 32 cartes.
- Coinche enrichie : annonces, Tout Atout (TA), Sans Atout (SA), capot et générale ; réglages validés avant le lancement de la partie.
- Bots remplaçant les sièges vacants, au minimum heuristiques ou par recherche ; arène reproductible et mesure de qualité des bots. L’entraînement neuronal passe en P1 et ne bloque pas la livraison.
- Salons privés par code, choix des sièges, partie avec 1 à 4 humains, reconnexion, score et fin de partie.
- Application Android installable (APK de test), table jouable sur téléphone, sans accès aux cartes adverses.

### 1.2 P1 — si le calendrier le permet

- Deux ou trois niveaux de bots effectivement différenciés par leur qualité mesurée.
- Historique de parties terminées et paramètres d'accessibilité complémentaires.
- Entraînement neuronal, export CPU, distribution des modèles promus et analyse des erreurs ; expérimentation après gel des profils.

### 1.3 Hors MVP

Matchmaking public, Elo public, tournois, liste d'amis, chat vocal, monétisation, iOS, mode hors ligne, spectateurs et publication obligatoire sur le Play Store. Aucun achat de GPU ni service cloud d'entraînement permanent prévu.

### 1.4 Évolution prévue : jeu solo hors connexion (P2)

Après le MVP, permettre à un joueur de lancer, jouer, terminer et reprendre une partie contre trois bots sans Internet, sans compte distant obligatoire et sans contacter le serveur. Intégrer le moteur Rust et au moins un ensemble d'agents compatibles directement dans l'application. La prise en charge complète du mode hors connexion reste P2 ; en revanche, l'indépendance du moteur et l'abstraction de session décrites en §2.2 et §9.1 sont des contraintes P0 pour éviter une réécriture ultérieure.

## 2. Découpage en deux dépôts

| Dépôt (nom provisoire) | Responsabilité | Ne doit pas contenir |
|---|---|---|
| `colver-fork` | Règles, état, actions légales, scores, observations, bots, entraînement, crate de session Rust, tests, bindings Python | HTTP, comptes, salons, logique mobile |
| `belote-app` | Backend, persistance, salons, transports, WebSockets, application mobile, déploiement | Réimplémentation des règles et des décisions du moteur |

Le dépôt applicatif référence une version épinglée du moteur (tag ou commit reproductible, wheel Python construite en CI). Aucun déploiement ne doit dépendre d'une branche flottante. Les arborescences détaillées seront décidées après inspection ; ne pas déplacer les modules upstream pour satisfaire un schéma théorique.

### 2.1 Architecture cible

```text
Android (Expo / React Native / TypeScript)
                     │ HTTPS / WSS
                     ▼
Reverse proxy Caddy → FastAPI + workers de bots
                      │         │
                      │         └── modèle versionné + Colver
                      ├── colver-session (bindings Python / PyO3)
                      ├── PostgreSQL (parties, joueurs, événements)
                      └── Redis (si besoin de coordination multi-processus)

Entraînement hors production : Mac / PC → évaluation → artefacts → publication
```

Séparer la logique métier déterministe, les entrées/sorties réseau et les calculs des agents. Pas de Kubernetes ni de microservices distribués pour le MVP. Toute dépendance nouvelle doit être justifiée par une exigence.

### 2.2 Portabilité et cible hors connexion (P0 architectural, P2 fonctionnel)

```text
React Native — écrans et composants communs
    └── GameSession (contrat indépendant du transport)
        ├── OnlineGameSession  [MVP]
        │   └── HTTPS/WSS → FastAPI → PyO3 → colver-session → Colver Core + agents
        │                   └── PostgreSQL
        └── OfflineGameSession [post-MVP]
            └── module natif Expo/Kotlin → bindings Rust → colver-session → Colver Core + agents
                └── persistance locale SQLite
```

- Le cœur Rust, les règles, les transitions, la représentation des actions et les agents ne doivent dépendre ni de FastAPI, ni de Python, ni du réseau, ni d'une base distante. Les bindings PyO3 et futurs bindings Android sont des adaptateurs distincts. Isoler entraînement, outils de debug et dépendances GPU/serveur dans des fonctionnalités ou crates optionnelles ; l'inférence CPU et les règles doivent rester compilables sans pipeline d'entraînement.
- Injecter les entrées/sorties nécessaires (hasard, stockage, horloge si applicable) aux frontières ; aucune requête HTTP, aucun téléchargement implicite de poids ni accès à un chemin serveur dans le cœur au moment de jouer. Les artefacts sont fournis par l'hôte (backend ou application native).
- Prévoir un contrat partagé de session, d'actions, de vues joueur, d'événements et de snapshots versionnés. Ne pas dupliquer les calculs de score dans Kotlin/TypeScript. Le mode en ligne reste sous autorité serveur ; le mode local ne peut jamais fournir un résultat supposé fiable pour une partie en ligne ou un futur classement public.
- La chaîne native Android envisagée est Rust compilé pour `aarch64-linux-android`, bindings Kotlin (UniFFI ou JNI selon audit), module Expo natif et build Android personnalisé. Ne pas implémenter ce pont natif, SQLite ou un second transport en production durant le MVP. La validation des dépendances portables peut être amorcée dans ENG-00 ; les builds et benchmarks Android complets sont un lot P2.

## 3. Audit préalable de Colver (ENG-00)

Le README upstream documente un cœur Rust, des bindings Python et WASM, des actions d'enchères sur 43 indices, des actions de jeu sur 32 cartes et des agents heuristiques, neuronal et par recherche. Ces informations ne remplacent pas un audit de la révision effectivement utilisée.

Avant toute modification :

1. Cloner le dépôt, noter URL, commit exact, toolchains et dépendances ; conserver `LICENSE` et les notices.
2. Cartographier modules réels : cartes/bitsets, contrat, enchères, état, génération des actions, scoring, sérialisation, agents, solveur, déductions, encodages ML, PyO3 et WASM.
3. Exécuter `cargo test -p colver-core` et `cargo run -p colver-core --bin bench --release` si les cibles existent à la révision épinglée. Noter tests ignorés et causes, temps, matériel et options de compilation.
4. Installer les bindings comme indiqué dans le README de cette révision, lancer une partie et capturer un scénario reproductible de référence.
5. Identifier les constantes implicites : nombre de couleurs d'atout, maximum du score, deux équipes contre quatre sièges, phase initiale d'enchères, formes de tenseurs, hypothèses de coupe, tables du solveur.
6. Établir la compatibilité des scripts d'entraînement sur Mac (Metal) et Windows/PC (CPU, puis PyTorch/ROCm si pertinent). Ne pas supposer que Candle supporte ROCm uniquement parce que PyTorch le supporte.
7. Repérer les dépendances qui empêcheraient de compiler le cœur et les agents d'inférence CPU pour Android ARM64 : FFI Python, systèmes de fichiers, GPU, chargement distant de modèles, threads et bibliothèques natives. Documenter les obstacles et proposer une séparation des fonctionnalités ; ne pas engager le portage Android complet dans ENG-00.
8. Écrire un rapport d'audit court avec options, risques, tests de référence et proposition du premier petit changement. Garder la version upstream fonctionnelle.

**Sortie attendue :** baseline reproductible et plan de migration, aucune refonte massive. Les benchmarks et compatibilités de ce document sont des objectifs ou hypothèses, pas des résultats mesurés.

## 4. Règles configurables et décisions produit

### 4.1 Référence normative et profils

Le document compagnon `docs/rules/house-rules.md` est la référence fonctionnelle des profils maison et contient les décisions PLAY, BID, ANN, les politiques de score, 25 fixtures chiffrées, la politique de repli (§1.1) et les arbitrages ARB-01–ARB-13, tous résolus (§9). Copier les deux fichiers dans le fork ; ne pas recopier une deuxième version des règles dans le backend. Les choix explicites du propriétaire dérogent à Belote.com : notamment annonces perdues en cas de chute, capot/générale spontanés sans revalorisation automatique, seuil de 82 en classique même avec belote adverse. Aucun profil ne prétend être officiel FFB ou identique à un produit tiers.

| Profil | Fonction |
|---|---|
| `upstream_legacy` | Baseline interne, révision épinglée, comportement inchangé |
| `house_coinche` | P0, annonces, TA/SA et générale |
| `house_contree` | P0, scoring distinct ; options exactes à arbitrer ARB-06 |
| `house_classic` | P0, donne/prise en deux tours |
| `house_classic_announcements` | Option de la classique, portée et scoring ARB-08 |

`Ruleset` est une configuration typée, validée, immuable durant le match, versionnée avec empreinte canonique. Les profils sont des compositions de politiques de donne, enchères, atout, légalité, annonces, belote, validation d’objectif, score et fin de partie. Les règles effectives et versions sont persistées dans snapshots et données d'entraînement.

### 4.2 Options et restrictions

Options UI : score cible (1000 par défaut, 501/701/1500/2000 disponibles), suites/carrés, TA/SA, générale, niveau/budget bot, timer. Seules les configurations validées de la famille sont exposées, aucune combinaison arbitraire. Pas de TA/SA ni de générale annoncée dans la classique. Les politiques internes ne sont pas un catalogue de toggles ; rejet explicite des combinaisons non supportées.

### 4.3 Registre des arbitrages

Mise à jour du 21 décembre 2026 : les arbitrages ARB-01–ARB-13 sont tous résolus dans le §9 du règlement compagnon (v0.4), ARB-10–13 par le propriétaire et ARB-01–09 par la politique de repli décidée par le propriétaire : en cas de doute, cohérence du règlement maison, puis règle la plus commune (`docs/rules-survey/`), puis Belote.com. Toute règle ajoutée ainsi est écrite dans le règlement avec sa source et signalée au propriétaire, qui peut la réviser.

Mesurer les règles réellement nécessaires dans des tests par petits lots ; utiliser la notation CFN existante lorsque compatible avec les modes étendus, la versionner si nécessaire. Pour le scoring isolé, fixtures structurées indépendantes des mains complètes ; compléter par des donnes CFN rejouables.

## 5. Spécification fonctionnelle du moteur

### ENG-01 — État et primitives communes

- 32 identités de carte uniques ; rang et couleur stables ; représentation compacte existante conservée si elle convient.
- Sièges N/E/S/O ; partenaires opposés (N/S et E/O) ; direction et rotation du donneur conformes à chaque profil et aux conventions internes vérifiées.
- État interne : mains, paquet non distribué si nécessaire, carte retournée, donneur, tour courant, phase, contrat avec siège déclarant, plis joués et courant, score équipe, plis individuels, annonces, historique public et configuration.
- Séparer l'état complet (autorité de jeu) d'une vue d'observation filtrée pour un siège. Aucune main adverse, graine de mélange, paquet caché ni annonce secrète ne sort par les vues joueur/bot.
- Conserver les indices de cartes upstream ; ne pas déduire la force d'une carte de son index brut. Les règles définissent force, valeur et légalité.
- Générateur pseudo-aléatoire injectable et mélange reproductible en simulation ; source de hasard imprévisible en production. Une donne de tests peut être injectée sous contrôle du harness de test uniquement.

### ENG-02 — Modes d'atout et résolution des plis

Modèle conceptuel : `Trump::Suit(Suit) | AllTrump | NoTrump`. Fonctions pures : valeur, puissance contextuelle, cartes légales, gagnant du pli. Employer des types séparés pour rang naturel d'annonce et ordre de jeu.

Barème maison de référence (ordre des colonnes : As, 10, Roi, Dame, Valet, 9, 8, 7) :

| Mode | A | 10 | R | D | V | 9 | 8 | 7 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Hors atout | 11 | 10 | 4 | 3 | 2 | 0 | 0 | 0 |
| Atout couleur | 11 | 10 | 4 | 3 | 20 | 14 | 0 | 0 |
| TA | 6 | 5 | 3 | 1 | 14 | 9 | 0 | 0 |
| SA | 19 | 10 | 4 | 3 | 2 | 0 | 0 | 0 |

Atout/TA : V > 9 > A > 10 > R > D > 8 > 7. Hors atout/SA : A > 10 > R > D > V > 9 > 8 > 7. En TA/SA une autre couleur ne peut pas remporter le pli. Les règles PLAY-01 à PLAY-09 du règlement compagnon sont la référence, notamment obligation de sous-couper sur adversaire maître et de monter en TA même sur le partenaire ; SA fournir sans monter. Vérifier 152 points de cartes + 10 de der dans les trois modes, hors bonus.

### ENG-03 — Enchères, contrats et générale

`ContractKind` conceptuel : `Points(u16)`, `Capot`, `Generale`, associé au mode d'atout et au siège déclarant. En coinche/contrée, enchères chiffrées de 80 à 160 par pas de 10, capot supérieur, générale supérieure si autorisée. Une surenchère doit être strictement supérieure ; pas de hiérarchie inventée entre les couleurs. Légalité de passe, coinche, surcoinche et fin de phase régies par BID-01 à BID-11.

- Quatre passes initiales : donne annulée, rotation déterministe, aucun score ajouté.
- Après contrat valide, transition au jeu et entame définie par le profil.
- Capot : les huit plis de la même équipe ; générale : les huit plis du même déclarant. Le partenaire gagnant ne serait-ce qu'un pli fait échouer la générale.
- Conserver le siège déclarant jusqu'à la résolution et distinguer l'objectif de contrat du bonus / montant au score.
- Ne pas réutiliser le code `>= 250` comme test de capot/générale. Pas de débordement au-delà de 500 ou avec les multiplicateurs.

### ENG-04 — Annonces et belote-rebelote

- Détection dans la main complète en utilisant les rangs naturels consécutifs (7, 8, 9, 10, V, D, R, A), non l'ordre des cartes d'atout.
- Suites (3/4/5 cartes ou plus selon profil), carrés de rang valide ; détecter les combinaisons qui se chevauchent et empêcher le double comptage interdit.
- Valeurs de départ coinche : tierce 20, cinquante 50, cent 100 ; carrés V 200, 9 150, A/10/R/D 100. Carrés 7/8 exclus ; barème SA à confirmer ARB-02, ne pas introduire de variante non validée. Les suites longues et la priorité en cas d'égalité suivent les règles ANN du règlement compagnon.
- À partir des choix déclarés, comparaison par nature/hauteur et atout selon profil ; seul le camp gagnant valide ses annonces ordinaires ; égalité parfaite : seules les annonces maximales à égalité sont retenues dans les deux équipes.
- Belote-rebelote : couple R/D dans une couleur autorisée, 20 points lorsque les conditions temporelles/annonces sont remplies ; aucune en SA, jusqu'à quatre en TA. Ne pas l'assimiler aux suites/carrés.
- Événements : proposition privée, déclaration publique de nature, résolution, révélation autorisée, attribution score. Rendre les informations publiques disponibles aux agents uniquement au moment légitime.
- La proposition de meilleure annonce est facultative (déclarer ou renoncer) et doit être effectuée à partir de la seule main du joueur et ne doit pas comparer secrètement les mains adverses.

### ENG-05 — Score et résultat

Créer une politique de score pure et testable qui prend la configuration et le résultat brut de la donne. Elle calcule : points cartes, dernier pli (bonus de base dix de der), capot réel, générale réelle, annonces retenues, belote, réussite/chute, transferts, multiplicateurs, arrondis, score final par équipe. Exposer un détail `ScoreBreakdown` permettant à l'UI d'expliquer le résultat sans recalcul.

Ne pas fusionner : points des cartes, points utilisés pour vérifier le contrat, valeur du contrat et points crédités au match. Les fixtures doivent couvrir chaque cas de réussite/chute, notamment les multiplicateurs, annonces et égalités. Utiliser des entiers avec opérations contrôlées ou fractions exactes pour conversions ; arrondir uniquement au moment prévu. Le score cumulatif ne dépend jamais des choix du client.

### ENG-06 — Belote classique

Séparer stratégie de distribution/prise du jeu de la carte commun : cinq cartes chacun, carte retournée, premier tour propose la couleur retournée, second autorise une autre couleur, passe complet annule la donne. Si prise, le preneur reçoit la carte retournée et son complément ; les autres reçoivent chacun leur complément jusqu'à huit cartes. Ne pas renseigner prématurément les futures cartes dans les observations. Après prise, utiliser les fonctions communes de plis et la politique de score classique. Litige 81/81 = chute ; seuil de 82 points de plis, même avec belote adverse. Prévoir des actions `Take`, `Pass`, `ChooseTrump` distinctes des enchères en points.

### ENG-07 — Machine d'état et transitions

```text
Coinche/contrée : Deal → Bidding → Play (+ déclarations) → Scoring → Deal ou MatchEnd
Belote          : PartialDeal → TakeRound1 → TakeRound2 si besoin → CompleteDeal
                  → Play → Scoring → Deal ou MatchEnd
```

Les phases de déclaration peuvent être intégrées aux transitions du premier pli et de révélation ou modélisées comme sous-états explicites ; ne pas déplacer la temporalité légale pour simplifier le code. Une action illégale ne change ni état ni score. Après `MatchEnd`, aucune action de jeu n'est acceptée. Une donne annulée ne génère pas une victoire fictive. Exposer le joueur actif et les actions légales exclusivement pour les destinataires autorisés.

## 6. Contrat d'intégration Rust / Python et session portable

### ENG-08 — Interface publique et persistance

L'API cible ci-dessous définit des capacités et non des signatures upstream promises. L'adaptateur devra s'aligner sur les bindings réellement disponibles et documenter toute rupture. Créer une crate Rust `colver-session` (nom proposé) qui implémente les capacités ci-dessous, les vues filtrées, événements et snapshots. Rust reste la source de vérité ; Python orchestre le transport, les salons et la persistance. Le futur module natif réutilisera la même crate sans Python.

```text
create_match(ruleset, trusted_seed?) -> MatchHandle
start_deal(handle) -> Event[]
legal_actions(handle, seat) -> Action[]
observe(handle, seat) -> PlayerView
apply_action(handle, seat, action) -> ActionResult
snapshot(handle) -> TrustedSnapshot
restore(snapshot) -> MatchHandle
result(handle) -> MatchResult?
```

En mode en ligne, ne jamais permettre à l'utilisateur mobile de créer ou restaurer directement un état interne arbitraire : le backend est seul habilité à appeler les opérations de confiance. Dans le futur mode hors connexion, l'adaptateur natif local crée et restaure les snapshots de ses propres parties, sans accès direct de l'UI à l'état complet ; ces snapshots locaux ne sont jamais acceptés par le serveur comme résultats de parties en ligne. Vérifier le siège, la phase, les actions légales et la révision avant application. Le résultat de transition comprend événements publics/privés typés, état/révision mis à jour, score détaillé si applicable. Sérialiser des types lisibles (couleur, rang, type d'action) plutôt que dépendre d'entiers ML dans l'API réseau.

Exemple indicatif d'action métier :

```json
{"type":"bid","contract":{"kind":"points","value":100,"trump":"hearts"}}
```

Exemple indicatif de vue filtrée :

```json
{
  "schema_version": 1,
  "revision": 12,
  "phase": "play",
  "seat": "south",
  "current_player": "south",
  "contract": {"kind":"points","value":100,"trump":"hearts","bidder":"north"},
  "own_hand": ["JH","9H","AS"],
  "trick": [],
  "hand_sizes": {"north":3,"east":3,"south":3,"west":3},
  "match_scores": {"ns":320,"ew":210},
  "legal_actions": [{"type":"play_card","card":"JH"}]
}
```

La vue est illustrative et abrégée, pas une fixture légale exhaustive. Définir les codes de cartes, siège, équipes, convention de rotation et phases dans un schéma versionné commun. Inclure les règles effectives/publiques et le détail des scores dans la vue appropriée. Les messages d'erreur sont stables (`NOT_YOUR_TURN`, `INVALID_ACTION`, `WRONG_PHASE`, `STALE_REVISION`, etc.) et n'affichent pas d'information privée. Mapping Python typé, tests de round-trip, documentation d'un exemple complet (création, donne, action, résultat, restauration).

Snapshot versionné : état complet + version moteur/règles et hasard nécessaire à la reprise. Ne pas exposer ce format aux clients du serveur ; en mode P2, le conserver dans le stockage privé de l'application, derrière l'adaptateur natif. Une version incompatible échoue explicitement ou passe par migration testée. Replay des actions de domaine et résultats des événements à partir du même état initial ; tests de reprise avant/après chaque phase. Les logs de production ne journalisent pas les mains cachées ni les secrets d'authentification.

## 7. Agents et entraînement ML

Les bots heuristiques et par recherche ainsi que leur arène sont P0. Les lots neuronaux AI-02/03 sont P1 pour l'entraînement effectif et l'export ; versionner dès P0 les actions et observations, ne pas lancer de campagne longue avant validation des profils. AI-04 fournit également les critères de promotion des bots de recherche.

### AI-01 — Architecture

Même moteur pour humains, heuristiques, agents de recherche, entraînement et production. Une IA reçoit uniquement sa propre observation privée et l'histoire publique ; le moteur peut détenir toutes les mains mais l'agent réel ne doit jamais les lire. Un solveur à information parfaite est acceptable uniquement comme oracle de simulation/évaluation clairement identifié ; il ne joue pas directement à partir de la donne secrète en production.

- Bot de secours : choix heuristique légal, déterministe si seed fixé ; opérationnel pour chaque profil MVP.
- Bot de recherche : réutiliser IS-MCTS / IS-DD selon audit ; échantillonner des mondes compatibles avec les observations, les cartes révélées et les contraintes déduites. Adapter solveur, tables de transposition, heuristiques, couleurs et politique de récompense. Limiter le temps/les nœuds, renvoyer une action légale de secours si timeout.
- Agents neuronaux : stratégie initiale de deux familles de jeu, avec deux rôles (prise/enchères et jeu de cartes) pour chaque famille. Quatre modèles conceptuels ; partage éventuel d'encodeur à mesurer, pas une contrainte. Les annonces explicites peuvent être traitées par une politique déterministe compatible avec l'observation tant que l'action propre à une annonce n'est pas couverte par le modèle.
- Conserver les modèles upstream uniquement si version du schéma, profil et sémantique sont compatibles. Ne jamais présenter un réseau entraîné sur quatre atouts comme fiable pour TA/SA sans évaluation. Les licences des poids sont distinctes de la licence du code.

### AI-02 — Action space et observations

Pour coinche : 9 montants × 6 atouts = 54 ; 6 capots ; 6 générales ; 3 actions passe/coinche/surcoinche = 69 sorties possibles **si** toutes les formes sont autorisées par le profil. Les 69 ne représentent que les enchères, pas les actions de déclaration. Le jeu de cartes garde les 32 identités stables. La belote dispose de son propre espace de prise, différent de la coinche. Préserver si possible les 43 anciens indices et ajouter les actions en fin ; sinon migration versionnée explicite. Le choix de 69 est une cible et non un permis de modifier tous les tenseurs avant audit.

- Masque d'actions booléen fixe par phase, issu du moteur : ce que le profil autorise ET ce que l'état autorise. Le réseau ne décide que parmi les actions valides ; une décision reste contrôlée à l'application.
- Une action de passe/coinche/surcoinche peut être interdite par l'état même si le profil la connaît. La fin de donne ne doit pas tenter un argmax sur un masque vide.
- Observations : main, siège/ordre relatif, plis et cartes publiques, historique d'enchères, déclarations révélées, score, contrat, phase, tour, configuration effective (encodée explicitement), etc. Aucun futur caché ni résultat de résolution non encore public.
- Versionner `observation_schema`, `action_schema`, `ruleset_schema`, formes des tenseurs, valeurs et normalisation. Tests de stabilité, round-trips et alignement entrée/masque/cible ; exprimer la récompense selon le profil et calibrer l'échelle (score ou victoire) pour qu'une variante à forte récompense numérique ne domine pas artificiellement tout l'apprentissage.
- Test d'invariance d'information : deux états identiques du point de vue du siège mais différents sur les mains adverses produisent la même observation et le même masque. Avec RNG et modèle fixés, la décision doit également rester indépendante du secret réel.

### AI-03 — Pipeline d'entraînement hors production

1. Baseline : faire jouer des bots légaux (aléatoire, heuristique, recherche) et stocker des références reproductibles. Ne pas entraîner un moteur dont les règles changent quotidiennement.
2. L'audit Claude fourni par le propriétaire signale un feature CUDA imposé dans colver-core ; vérifier sur le commit réel, mettre les backends GPU derrière des features optionnelles et établir un build CPU sans CUDA. Ni le Mac M4 Pro ni la RX 9070 XT ne sont NVIDIA. Adapter le pipeline d'origine si Candle/Metal est viable. Tester CPU sur les deux machines ; challenger PyTorch/MPS ou PyTorch/ROCm si l'entraînement local GPU est bloqué ou trop lent. Ne pas réécrire Candle ni porter tout le moteur Rust vers Python. Mesurer l'interopération Rust↔Python, privilégier les lots plutôt que les appels unitaires si nécessaire.
3. Entraîner par self-play sur les profils validés : configuration tirée au début d'un match et fixe jusqu'à sa fin. Échantillonnage stratifié des profils et cas TA/SA, annonces, capot/générale (y compris situations rares) sans introduire de biais d'information. Mélanger aussi les adversaires historiques/heuristiques pour éviter une progression uniquement contre soi-même.
4. Checkpoints reprenables : poids, état optimiseur, compteur d'étapes, RNG lorsque possible, paramètres, échantillonnage/replay et versions. Comparer les runs sur des seeds distinctes entre apprentissage et validation. Limiter le nombre d'étapes, mémoire tampon et temps ; stop manuel et reprise testés.
5. Exporter un artefact de poids exploitable par une inférence CPU indépendante de Python, ou convertible de manière déterministe vers ce format (choix à valider via un test de parité des logits/actions). Prioriser la portabilité vers Android ARM64 : aucun GPU obligatoire, pas d'opérateur réservé au serveur, pas de téléchargement de poids à chaque décision. Documenter format, taille, dépendances/runtime et procédure d'export ; ne pas livrer d'artefact exécutable opaque non vérifié. Conserver un manifeste JSON et somme de contrôle avec chaque modèle. La parité CPU serveur du modèle est requise avant promotion P1, le test sur Android est P2 ; la quantification est facultative et nécessite une réévaluation de la qualité.
6. Évaluer et publier uniquement les modèles approuvés ; conserver modèle de retour et heuristique de secours. Une modification du schéma ou des règles exige une vérification/revalidation ; aucune mise à jour chaude du modèle ne doit changer une partie en cours (version épinglée à son démarrage).

Manifeste minimum : ID/version modèle, famille et profils couverts, commit moteur, schémas, dataset/seeds, configuration de run, métriques par profil, format, hash, licence applicable et date. Données de simulation synthétiques seulement pour le MVP ; pas d'aspiration de parties d'un service tiers.

### AI-04 — Évaluation et critères de promotion

- Arène avec parties appariées (mêmes distributions et rôles permutés), plusieurs seeds et adversaires non identiques au train ; historique des résultats conservé.
- Évaluer par profil et mode d'atout : points par donne, delta moyen, taux victoire, taux réussite de contrats, calibration des enchères, coût CPU p50/p95/p99, erreurs et temps morts. Inclure une suite de positions tactiques vérifiables.
- Exigence dure : 0 action illégale acceptée, 0 fuite de secret, 0 crash sur corpus de validation ; toute infraction bloque la promotion.
- Pour promouvoir un nouveau modèle : avantage mesurable sur le bot heuristique de référence, non-régression significative par rapport au dernier modèle validé sur chaque profil ciblé, et latence compatible avec les budgets. Fixer la taille d'échantillon et le seuil d'effet au rapport de baseline (proposition : commencer à 1 000 donnes appariées par profil et fournir un intervalle d'incertitude ; cas rares testés séparément avec positions ciblées). Ne pas confondre victoire sur bot aléatoire et bon niveau humain.
- Si résultats insuffisants à l'échéance, utiliser heuristique/IS-MCTS ajustés ; annoncer le niveau réellement disponible. Un modèle universel qui ignore les annonces ou surenchérit systématiquement n'est pas un succès.

### 7.1 Dimensionnement entraînement

| Poste | Configuration connue | Plan |
|---|---|---|
| MacBook Pro | M4 Pro, 24 Go unifiés | Développement, CPU et test Candle/Metal, PyTorch MPS si choisi |
| PC Windows | Ryzen 7 9700X (8C/16T), RX 9070 XT 16 Go, 32 Go RAM DDR5 | Simulations CPU, GPU PyTorch/ROCm selon versions compatibles, campagnes longues |
| GPU cloud | Aucun initialement | Seulement si les benchmarks locaux démontrent un besoin |

Benchmark initial : même commit, configurations et seeds, warm-up, test CPU mono/multithread, court entraînement (p. ex. 50 000 étapes ou 5–10 minutes), taux étapes/s, VRAM/RAM, utilisation, température et temps de reprise. Mesurer les deux machines avant d'extrapoler une campagne de plusieurs millions d'étapes. Ne pas engager 50M étapes ou un coût cloud sans résultat intermédiaire et validation du propriétaire.

## 8. Backend multijoueur (dépôt applicatif)

### APP-01 — Stack et comptes

Python/FastAPI asynchrone, bindings versionnés, PostgreSQL, SQLAlchemy + Alembic ; Caddy (TLS), Docker Compose. Redis seulement si plusieurs processus, file de tâches ou besoin de coordination l'exigent : garder PostgreSQL comme source durable. Séparation API, orchestration, workers, accès données. Authentification légère : pseudonyme et jeton de session opaque à identifiant stable, sans imposer l'email au MVP ; préciser l'expiration, révocation, stockage sécurisé mobile et récupération de session. Le pseudonyme n'est pas une identité d'autorisation. Limiter le taux de tentatives de codes de salon. Les tokens ne vont pas dans les logs/URLs.

### APP-02 — Salons, parties et protocole

API indicative : `POST /sessions`, `POST /rooms`, `POST /rooms/{code}/join`, `PATCH /rooms/{id}/settings`, `POST /rooms/{id}/start`, `GET /matches/{id}` (vue filtrée), `/ws/matches/{id}`. Créateur seul configure et lance. Un siège appartient à une session authentifiée ; quatre sièges distincts et au moins un humain pour une partie en ligne ; les places libres sont affectées aux bots lors du lancement. Configuration verrouillée après start. Les codes sont non prévisibles, temporaires, et ne remplacent pas le contrôle d'accès. Gérer salon fermé/plein, départ avant démarrage et expiration.

Exemple d'enveloppe WS client :

```json
{"type":"game.action","request_id":"uuid","expected_revision":12,"payload":{"type":"play_card","card":"JH"}}
```

Messages serveur : `game.snapshot`, `game.events`, `game.ack`, `game.error`, `presence.changed`; révision monotone, ID de partie, version de protocole et identifiant de requête si applicable. Transport HTTPS/WSS, authentifier dès connexion (mécanisme sécurisé à documenter), vérifier l'appartenance. Aucune valeur `seat` envoyée par le client ne prime sur la session. Envoyer un snapshot filtré au branchement/rebranchement et des vues/événements personnalisés ensuite. Jamais de diffusion globale d'un état interne.

### APP-03 — Concurrence et durabilité

- Sérialiser les actions par partie (single writer). Si plusieurs workers API, mécanisme interprocessus ou verrou transactionnel et compare-and-swap de révision ; un verrou Python local seul n'est pas suffisant.
- `request_id` idempotent lié à la session/partie ; dédupliquer répétitions liées au réseau. Une révision obsolète renvoie `STALE_REVISION` et resynchronisation.
- Transaction : valider, appliquer, enregistrer état + événement/résultat + révision, puis diffuser après commit. Rejouer depuis snapshot et journal ou restaurer snapshot complet, tester les coupures entre commit et diffusion. La persistance doit couvrir aussi les tours des bots.
- Les décisions IA s'exécutent hors boucle WebSocket (pool processus/threads seulement si binding libère le GIL et après mesure). Capturer une révision, calculer sur une observation, réappliquer sous contrôle du serveur seulement si échéance/révision encore valides. Limiter concurrence et délai ; toujours pouvoir utiliser un bot de secours. Éviter les jobs doublons ; gérer les workers crashés.
- Reconnexion : siège réservé à l'identité authentifiée, snapshot complet filtré, révision, reprise sans doublon. Proposition à confirmer : période de grâce avant remplacement temporaire par bot ; restitution du siège à une frontière de tour sans concurrence. Délais gérés côté serveur ; aucune action du client pendant une prise en charge bot concurrente. Minuteur de tour côté serveur avec valeur proposée 30 s configurable ; délai artificiel bot proposé 0,5–1,0 s indépendant du budget de calcul ; si expiration, bot de secours joue une action légale. Délais à valider durant la tranche verticale.
- Tables indépendantes ; limiter la taille des messages, ping/pong, délais d'inactivité, retry avec backoff ; stockage et nettoyage des salons expirés. Pas de trafic continu frame par frame, uniquement événements métier.

Entités minimales : `sessions/users`, `rooms`, `room_seats`, `matches` (ruleset et version moteur/modèle épinglées), `match_seats`, `game_snapshots`, `game_events` (unique match/revision et idempotence), `match_results`. Structure exacte à affiner par migrations. Sauvegarder la base hors VPS, définir rétention et suppression, limiter données personnelles au nécessaire.

## 9. Application Android (React Native / Expo)

TypeScript, Expo, navigation, Zustand si utile, client HTTP/WS typé. Écrans : entrée pseudonyme/session, accueil, créer/rejoindre salon, table/sélection sièges, enchères/prise, jeu de cartes, annonces, score/fin et reprise. Layout mobile lisible en portrait ou orientation retenue après prototype ; adapter petits écrans et zones sûres. Les ressources graphiques doivent être originales ou sous licence compatible (notamment les cartes), sans reprendre les actifs du site Colver ou d'un jeu commercial.

- Une seule source de vérité : snapshot filtré de la session (du serveur dans le MVP, du moteur natif local ensuite) ; état UI dérivé, aucune logique de scoring ni validation métier indépendante. Les cartes jouables viennent de `legal_actions` ; afficher clairement le tour, l'atout, le contrat et les annonces sans confondre enchère/combinaison. Distinguer carte sélectionnée, action en attente et action confirmée.
- Animations locales, pas de requête pour chaque frame ; ne pas masquer les erreurs serveur. Rattraper les états si reconnexion au milieu d'une animation. Désactiver les actions en attente, gérer retry/idempotence et retours en arrière si révision obsolète.
- UI : bouton passe/prise/coinche/surcoinche lorsque légal, choix montant et mode, liste de déclarations proposées, choix optionnel selon ARB-03, visualisation pli précédent, score détaillé et cumulatif. Cartes lisibles et indices texte/couleur accessibles ; ne pas se fier uniquement à la couleur.
- Tests unitaires d'état/client, tests d'intégration sur API de test, parcours E2E sur deux appareils/émulateurs puis quatre sièges, mise en arrière-plan, perte Wi-Fi, changement de réseau, reprise session et redémarrage serveur. Construire un APK signé de test ; conserver la clé de signature hors dépôt. La publication store n'est pas une condition MVP.

### 9.1 APP-04 — Abstraction de session portable (P0)

Dès la création de l'application, les écrans de jeu consomment une interface asynchrone indépendante du transport. Adapter les noms au code existant ; exemple indicatif, pas une signature Rust imposée :

```typescript
interface GameSession {
  getState(): Promise<PlayerView>;
  playAction(action: GameAction): Promise<ActionResult>;
  subscribe(listener: (state: PlayerView) => void): () => void;
  close(): Promise<void>;
}
```

La création/reprise d'une session est assurée par une factory adaptée au mode. Le protocole réseau, les jetons, les reconnexions, révisions et ACK restent dans `OnlineGameSession`. L'UI utilise les états filtrés, notifications et erreurs de domaine ; elle peut afficher une erreur de connexion spécifique si ce transport la signale. Dans le MVP, implémenter uniquement `OnlineGameSession` et une doublure légère pour tests ; ne pas créer un backend local fictif. La persistance de la connexion ne doit pas être un prérequis du rendu de la table. Tester les composants avec les mêmes vues métier via une doublure indépendante de WebSocket.

### 9.2 OFF-01 à OFF-04 — Mode solo hors connexion (P2, après avril)

1. **Portage natif (OFF-01).** Compiler Colver Core et les agents retenus pour Android ARM64 (`arm64-v8a`), fournir une API native asynchrone fondée sur le même contrat métier. Évaluer uniffi-bindgen-react-native, UniFFI/Kotlin ou JNI après audit des dépendances ; module natif Expo et development build personnalisé (Expo Go seul ne charge pas une bibliothèque native arbitraire). Ajouter les ABI supplémentaires uniquement selon les appareils réellement ciblés. Ne pas embarquer Python ni un serveur HTTP local. Exécuter les décisions IA hors du thread UI, autoriser l'annulation à la fermeture de partie et limiter les budgets de recherche.
2. **Modèles et agents (OFF-02).** Embarquer dans l'application un jeu de modèles standard validé pour les variantes hors connexion prises en charge (et un bot heuristique/recherche de secours). Aucune connexion requise au premier lancement de la partie locale. Les packs améliorés peuvent être téléchargés facultativement : vérifier leur provenance, manifeste, version du moteur, schémas, licence, intégrité, taille ; installation atomique, retour à la dernière version validée et version épinglée pendant la partie. Pas de mise à jour obligatoire pour jouer en local. Mesurer taille du build, mémoire, temps de décision, consommation et qualité des bots sur un téléphone de référence (Pixel 7 Pro), puis appareils moins puissants ; ne pas promettre la même vitesse que sur le VPS.
3. **Session locale et sauvegarde (OFF-03).** Implémenter `OfflineGameSession` au-dessus de l'API native. Partie locale avec un humain + trois bots, mêmes règles que les profils en ligne pris en charge ; choix des bots et des paramètres. Conserver snapshots et journal nécessaires en stockage privé (SQLite proposé), inclure versions, RNG et progression ; reprise après fermeture forcée, migration ou erreur explicite de compatibilité. Ne pas exiger session distante/pseudonyme authentifié. Distinguer visuellement mode local et en ligne. Aucune synchronisation de sauvegarde avec le serveur prévue ; ne pas utiliser les résultats locaux comme preuves de victoire distante.
4. **Validation et diffusion (OFF-04).** Tests de parité serveur/native sur corpus de replays et décisions légales (à mêmes règles et seeds), lancement en mode avion dès installation avec modèles embarqués, partie complète, reprise après redémarrage, cas d'absence/incompatibilité/corruption de modèle et d'épuisement du délai de calcul. Profilage p50/p95 du temps des bots, charge mémoire, autonomie et taille du package ; configurer budgets et niveaux selon mesures. Tester que la navigation et les animations restent fluides. L'absence de télémétrie/réseau ne doit pas empêcher le jeu. Les résultats locaux sont non compétitifs/non classés.

**Estimation indicative post-MVP :** 8–17 jours de développement hors entraînement et publication (à revoir après audit natif). La réussite du MVP ne dépend ni d'UniFFI, ni de la compilation Android de tous les agents, ni de la disponibilité de SQLite.

## 10. Stratégie de tests et critères d'acceptation

### 10.1 Moteur : cas minimum à couvrir

| ID | Scénario | Critère |
|---|---|---|
| T01 | Mélange / donne complète, puis classique partielle | 32 cartes uniques, conservation entre zones, 8 par siège après complément ; seed identique = même donne |
| T02 | Comparaison V/9/A et 10/R ; TA/SA | Ordre et valeur de référence ; une défausse hors couleur ne gagne pas en TA/SA |
| T03 | Fournir/couper/surcouper/partenaire maître | Masque exact attendu, dont sous-coupe et absence de couleur propres au profil |
| T04 | Tous passent, contrat, surenchère, coinche/surcoinche | Transitions/rotation/score conformes ; enchère illégale refusée sans mutation |
| T05 | TA/SA et générale activées/désactivées | Actions masquées en conséquence ; les paramètres incohérents sont refusés |
| T06 | Capot d'équipe vs générale individuelle | 8 plis équipe mais répartis = capot, pas générale réussie ; 8 plis déclarant = objectif générale réussi |
| T07 | Suites/carrés, cartes en commun, égalité | Aucune double attribution interdite ; sélection, priorité, révélation et score attendus |
| T08 | Belote/rebelote dans couleur, TA, SA | Bonus uniquement valide ; zéro SA, quatre possibles TA ; transfert/perte selon profil |
| T09 | Contrat juste réussi/chuté, égalité, capot, générale, ×2/×4 | ScoreBreakdown chiffré par profil, arrondi au bon moment ; aucun débordement |
| T10 | Belote : deux tours et tout le monde passe | Carte retournée attribuée au preneur, huit cartes chacun, visibilité pré-prise correcte |
| T11 | Fin de partie / égalité / donne annulée | Politique de fin de match et de donne maison respectée, pas d'action post-fin |
| T12 | Action illégale, siège erroné, carte absente | État, RNG et historique inchangés ; erreur explicite |
| T13 | Observation filtrée (deux mondes) | Pas de fuite directe/indirecte, même masque et observation pour même information disponible |
| T14 | Replay/snapshot restauré à chaque phase | État, légalité et résultat identiques après reprise, version incompatible rejetée |
| T15 | Baseline upstream | Corpus de référence inchangé dans `upstream_legacy` ; régression justifiée/documentée si correction de bug distincte |
| T16 | Bot timeout ou modèle incompatible | Fallback légal, pas de blocage ; état partie intègre |

En plus des exemples chiffrés validés manuellement, effectuer des tests de propriétés (conservation, actions légales, 8 plis de 4 cartes, alternance, déterminisme) et fuzzing des actions invalides. Objectif initial : au moins 10 000 donnes simulées par profil principal, seeds conservées lors des erreurs ; couvrir explicitement configurations rares/edge cases. Ce nombre ne dispense pas de tests ciblés. CI : format, lint, compilation, tests Rust et bindings, fixtures/replays, tests applicatifs ; exécution lourde planifiée ou manuelle, pas à chaque petite modification.

### 10.2 Tests réseau / production

| ID | Cas | Attendu |
|---|---|---|
| N01 | 4 humains, 1 humain + 3 bots, et équipes mixtes | Partie complète et résultat commun aux clients |
| N02 | Action réseau répétée, simultanée ou obsolète | Une seule transition validée ; retry stable ; resync |
| N03 | Déconnexion, changement réseau, mise en arrière-plan | Reconnexion au même siège avec vue à jour |
| N04 | Redémarrage API/worker après action validée | Partie restaurée, aucun score ou pli dupliqué |
| N05 | Accès à une autre table, action au nom d'autrui, code deviné | Refus sans information privée ; limitation de débit |
| N06 | Bot lent, crash, saturation workers | Fallback légal dans le délai ; autres tables non bloquées |
| N07 | Charge 25 puis 50 tables, plusieurs répartitions bots | Mesures p50/p95/p99, CPU/RAM, files, erreurs avec distribution réaliste des actions |

Objectifs MVP (cibles à vérifier, non garanties) : 25 tables simultanées en premier seuil, 50 en stretch ; p95 traitement serveur hors réseau <100 ms hors calcul IA ; bot standard p95 <200 ms, recherche forte p95 <1 s ou délai explicitement annoncé ; aucun secret exposé, aucune action illégale acceptée. Tester pics synchronisés et bon fonctionnement après plusieurs heures, mesurer sur le VPS retenu. Réduire budgets bots/concurrence ou augmenter capacité uniquement si nécessaire. Définir procédure de rollback (version moteur + modèle), restore de sauvegarde et monitoring.

### 10.3 Portabilité : garde-fous P0 et critères P2

| ID | Priorité | Critère |
|---|---|---|
| O01 | P0 | Tests du moteur et des agents de base sans réseau ; aucune dépendance Python/HTTP nécessaire au cœur de jeu. |
| O02 | P0 | Encodages métier versionnés ; écrans de table testables via une session de test sans serveur/WebSocket. |
| O03 | P0 | Compilation et fonctionnement CPU des bots P0 sans GPU ; export/inférence de tout modèle P1 promu avec manifeste et parité documentée. |
| O04 | P2 | Même fixture d'état initial et actions produit les mêmes transitions, vues filtrées et scores sur Android et serveur. |
| O05 | P2 | APK installé avec modèles embarqués, mode avion avant premier lancement : démarrer, terminer puis reprendre une partie locale sans réseau ni compte distant obligatoire. |
| O06 | P2 | Sauvegarde reprise après arrêt forcé, modèle absent/incompatible géré par fallback légal, modèles optionnels installés atomiquement. |
| O07 | P2 | Mesures sur plusieurs appareils, décision IA et UI fluides, budgets de recherche ajustables ; profils trop lourds désactivés explicitement plutôt que bloquer le jeu. |
| O08 | P2 | Impossible de soumettre un résultat local au backend en tant que partie en ligne authentique ; aucun transfert automatique d'état caché/privé. |

## 11. Infrastructure, exploitation et coût

VPS de départ : Linux, 4 vCPU, 8 Go RAM, ~75 Go SSD, pas de GPU ; région proche des joueurs. Pilotage via Docker Compose en un seul VPS, TLS Caddy, base non exposée sur Internet. Secrets via variables injectées/fichiers protégés, sans commit. Utilisateur non root dans les conteneurs, mises à jour dépendances, limites ressources et healthchecks ; rotation des logs ; sauvegardes chiffrées hors machine et essai de restitution. Déploiements reproductibles, tag applicatif et versions du moteur/modèle enregistrés. Collecter latence, files IA, CPU, RSS, stockage, connections et taux d'erreurs sans données privées. Tester coût de chargement des modèles et nombre de workers avant duplication mémoire.

Budget de cadrage (non devis ni tarifs garantis) : ~10–20 EUR/mois pour hébergement permanent + domaine (~10–20 EUR/an) + stockage éventuel ; pas de GPU permanent. Entraînement initial sur matériel déjà possédé : électricité. Ne pas exposer le PC ou Mac de développement comme serveur de production. Si cloud ponctuel nécessaire, valider coût après benchmark. Les artefacts de modèles/checkpoints doivent être exclus de Git, stockés avec contrôle d'accès, version et hash.

## 12. Feuille de route et gestion des travaux

Échéance 15 avril 2027, environ 16 semaines. Charge historique 227 h (~14–15 h/semaine) = budget de référence et non estimation validée ; la totalité du P0 est ambitieuse. Le propriétaire confirme toutes les variantes P0. Ne pas en retirer une sans arbitrage explicite ; entraîner des réseaux neuronaux n'est plus un critère bloquant. Réévaluer le budget après la tranche verticale puis après chaque extension. Une seule extension de règles active à la fois, chaque lot terminé par tests, revue et intégration.

**Décision du propriétaire (21 décembre 2026).** C'est un projet personnel : le périmètre complet est conservé et prime sur la date. Le 15 avril et les jalons ci-dessous sont indicatifs ; un dépassement de charge ou de date ne déclenche pas d'arbitrage de périmètre. Les estimations des tickets sont des ordres de grandeur, probablement pessimistes ; le temps réellement passé se constate au fil des lots.

**Ordre des extensions (validé le 21 décembre 2026).** La coinche maison en couleur passe avant TA/SA : c'est la variante la plus jouée, et elle pose la légalité et le score par profil dont les autres extensions ont besoin ; TA/SA, la plus invasive pour le solveur, vient ensuite avec la générale, derrière un schéma d'actions défini une seule fois. Toutes les variantes P0 sont prises en compte dès la fondation : `Ruleset`, `ScoreBreakdown` et schéma d'actions sont conçus pour TA/SA, générale, annonces, contrée et classique, afin qu'une extension ajoute une politique et ses tests sans refondre les types.

| Lot | Période cible | Critère de sortie |
|---|---|---|
| ENG-00 | 21 déc.–3 janv. | Audit versionné, baseline, build CPU, arbitrages ARB-01–ARB-13 résolus ; définir les limites du fork |
| Session + APP vertical | 4 janv.–7 févr. | Colver upstream legacy via crate session, FastAPI, WS, APK Android ; partie complète à 4 sièges avec bots, reconnexion simple ; pas de refonte des règles requise |
| EXT-01 | 8–21 févr. | Fondation `Ruleset` et score par profil, puis coinche maison en couleur : légalité, enchères, score, recherche et bot (tickets lots 2–3) |
| EXT-02 | 22 févr.–7 mars | Schéma d'actions v2, générale, puis modes TA/SA : valeurs, obligations, belotes, solveur et tests de recherche (lots 4–6) |
| EXT-03 | 8–21 mars | Annonces et belotes, observations et UI, tests de confidentialité (lot 7) |
| EXT-04 | 22–28 mars | Contrée maison, puis prise/distribution classique et intégration (lots 8–9) |
| Stabilisation | 29 mars–15 avril | Partie complète pour chaque P0, tests avec amis, charge, reprise, score, APK installé, gel des fonctionnalités |

Les dates sont des cibles, pas des garanties. Jalons : 7 février tranche verticale incontournable ; 7 mars revue des variantes et effort restant ; 21 mars décision explicite sur tout retard touchant la classique ou un autre P0 ; 28 mars gel des fonctionnalités. Ne pas repousser implicitement un P0 ; un dépassement de charge ou de date ne remet pas en cause le périmètre (décision ci-dessus). Réduire d'abord la sophistication AI/P1, ne pas rogner sécurité, légalité, score, reconnexion. L'entraînement neuronal P1 commence après gel des règles et évaluation des bots (possible après avril). Hors connexion P2 après MVP ; maintenir les frontières portables dès le premier lot.

Critère produit de succès : quatre amis terminent une partie privée à 1000 points sur Android, sans incident bloquant, score cohérent sur les quatre écrans ; tester aussi une partie à un humain + trois bots et chaque variante P0. Une variante partiellement implémentée ne compte pas comme livrée.

Fork : `master` est la ligne principale du fork et conserve l'historique upstream ; le travail se fait sur des branches thématiques (par exemple `docs/…`, `feat/…`, `fix/…`) fusionnées dans `master` par PR ; les correctifs upstream sont repris au cas par cas plutôt que par des merges automatiques après divergence. Stratégie confirmée par le propriétaire le 21 décembre 2026 (ARB-13). Backend FastAPI maintenu comme proposition cohérente avec l'expérience Python du propriétaire ; mesurer libération du GIL et p95 des workers. Alternatives Rust serveur (axum) seulement après mesure et décision, pas une migration simultanée.

### 12.1 Procédure de travail avec Codex / Claude Code

Ce document est un contrat de travail, pas une consigne de générer tout le projet en un seul prompt. Les futurs `AGENTS.md` et `SKILL.md` seront spécifiques à chaque dépôt et rédigés après audit, en fonction de l'arborescence et des commandes réelles. Un éventuel `CLAUDE.md` référencera les mêmes décisions plutôt que les dupliquer. Chaque ticket doit contenir ID, référence de règle, scénario(s), interfaces impactées, périmètre et tests attendus.

1. Lire les instructions du dépôt, audit et décisions de règles ; signaler les incohérences avant modification.
2. Proposer le plus petit changement testable, sans réécriture opportuniste, et ne modifier qu'un lot.
3. Écrire/mettre à jour tests et fixtures de référence ; exécuter format/lint/tests réels ; ne jamais annoncer un test non exécuté comme réussi.
4. Rendre compte : fichiers changés, tests, résultats, régression/risques, compatibilité modèles et schémas, validation humaine encore nécessaire. Conserver l'historique upstream et petits commits ; pas de push ni de location cloud sans demande.
5. Passer au lot suivant seulement après revue et acceptation du précédent. Mettre à jour docs spécifiques, version schéma si nécessaire et journal de décisions.

**Premier prompt conseillé à coller dans Codex/Claude après clonage :**

> Lis le cahier des charges et les instructions existantes. Exécute uniquement ENG-00. Inspecte le dépôt réel sans modifier la logique métier, identifie le commit, les modules, les tests, les encodages d'actions/observations, les bindings et le pipeline ML. Compile et teste si possible. Écris un rapport d'audit factuel : commandes exécutées, résultats, limites, dépendances à adapter, décisions ouvertes et premier petit ticket. Ne modifie pas les règles et ne lance pas un entraînement long avant validation de l'audit.

## 13. Références et limites

Sources de cadrage :
- Colver : https://github.com/Avo-k/colver — noter commit et licence ; audit des poids/notices et des actifs à vérifier dans le fork.
- Belote.com : les quatre règles publiques référencées dans `docs/rules/house-rules.md` ; le règlement maison prévaut sur elles.
- Backends Candle : https://docs.rs/candle-core/latest/candle_core/enum.Device.html
- Compatibilité AMD Windows : https://rocm.docs.amd.com/projects/radeon-ryzen/en/latest/docs/compatibility/compatibilityrad/windows/windows_compatibility.html
- PyTorch MPS : https://docs.pytorch.org/docs/stable/notes/mps.html
- UniFFI : https://mozilla.github.io/uniffi-rs/next/
- UniFFI React Native, option à évaluer : https://github.com/jhugman/uniffi-bindgen-react-native
- Expo : https://docs.expo.dev/develop/development-builds/introduction/
- Audit Claude transmis par le propriétaire : affirmations à vérifier dans le commit réel (tests ignorés, module web supprimé, poids MIT selon fiches, CUDA).

Les règles publiques diffèrent selon les régions et les profils. Le règlement maison et ses arbitrages ARB-01–ARB-13 priment, en indiquant explicitement les écarts aux références. Ce document ne prétend pas avoir exécuté ni audité intégralement le code Colver, ni confirmé les performances de l'extension, l'entraînement GPU ou la compilation/inférence native Android. Les signatures, technologies secondaires, estimations, délais de grâce, profils maison et cibles de capacité sont des propositions à vérifier. Aucun `AGENTS.md` ou skill d'intégration n'est encore créé ; ceux-ci seront construits à partir de l'audit et du présent cahier des charges.
