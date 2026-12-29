# ML-01 · Décision sur le pipeline d'entraînement

29/12/2026. Ticket ML-01 du lot P1 (`docs/tickets.md`) : « note de décision et petit prototype
mesuré ». Aucune règle de jeu n'est touchée.

## Point de départ

- **Ce qui existe :**
  - l'inférence CPU, en Rust, des réseaux d'enchères, de jeu (DMC), de croyances et de `playgen` ;
  - de quoi produire des données côté moteur (`bid_train_env.rs`, `dmc_env.rs`) ;
  - les liaisons Python.
- **Ce qui manque :** le code d'entraînement. Les modules `*_candle`, `gpu_rollout` et les binaires `train_*` sont déclarés mais absents du dépôt (audit, constat 1).
- **Les poids publiés ne servent pas** : ils ont tous été entraînés sous `upstream_legacy`, donc périmés pour tes règles (tout-atout et sans-atout, annonces, classique, barèmes). Même avec les sources de l'auteur, il faudrait tout réentraîner : elles économiseraient du code, pas du calcul.
- **Matériel :** MacBook Pro M4 Pro (8 cœurs performance, 4 économes, 24 Go, GPU Apple), sans carte NVIDIA.

## Options examinées

| Option | Verdict |
|---|---|
| Pas de neuronal (bots P0 seuls) | Reste le repli : les bots P0 suffisent à l'app. Le neuronal vise la force et la vitesse sur mobile. |
| Supervisé seul (imiter la recherche IS-DD) | Retenu comme **amorce**, pas comme méthode finale : plafonné par la recherche imitée. |
| Renforcement DMC (à la DouZero, méthode de l'auteur) | **Retenu.** Méthode éprouvée sur ce moteur et sur d'autres jeux de cartes à information cachée. |
| Candle (tout en Rust) | Écarté : outillage d'entraînement plus pauvre, itérations plus lentes. |
| Demander les sources à l'auteur | Possible en parallèle, sans changer le plan (il faut réentraîner de toute façon). |
| PC fixe (RX 9070 XT) sous Windows | Écarté : AMD indique « No ML training support » pour PyTorch natif sous Windows ; WSL2 refusé par le propriétaire. |
| Mac en journée, bridé | Écarté par le propriétaire. |

## Décision

1. **Méthode :** renforcement DMC pour le jeu de la carte, précédé d'une **amorce supervisée** où le réseau imite d'abord la recherche IS-DD. On part ainsi d'un bot déjà correct, ce qui raccourcit l'entraînement.
2. **Architecture :** celle que le moteur exécute déjà (`dmc_net.rs`, variante standard : trois couches cachées LayerNorm + ReLU, 32 valeurs Q). L'export PyTorch a été vérifié dans le moteur : écart de 4·10⁻⁶ au plus sur les valeurs Q (`training/check_export.py`). Aucune inférence nouvelle à écrire en Rust.
3. **Répartition :**
   - acteurs = le moteur Rust, qui joue les donnes avec le réseau sur CPU ;
   - apprenant = PyTorch sur le GPU Apple (MPS).
4. **Où et quand :** sur le Mac, la nuit, branché, **3 h au plus par nuit** (accord du propriétaire du 29/12/2026), sous le harnais `training/nightly/run_chunk.py`.
5. **Outillage hors du moteur :** PyTorch et NumPy, versions figées, dans un environnement à part (`.venv-train`). Le moteur reste sans Python ni GPU pour jouer.

## Mesures

Le 29/12/2026, sur le M4 Pro, sous le harnais, avec 6 fils sur 12 :
- 5 minutes de mesure, état thermique resté « normal », aucune pause ;
- mémoire disponible jamais sous 39 % ;
- poids aléatoires : seul le coût compte ;
- observation de 415 nombres, celle de `upstream_legacy`, dont la taille est proche de celle que ML-02 définira.

| Mesure | Cachée 1024 | Cachée 512 |
|---|---|---|
| Acteurs seuls, 6 fils (décisions de jeu / s) | 28 600 | 100 500 |
| Apprenant seul, GPU Apple, lots de 4096 (échantillons / s) | 269 000 | 800 000 |
| Apprenant seul, CPU 6 fils, lots de 4096 (échantillons / s) | 148 000 | 411 000 |
| **Ensemble** : acteurs 5 fils + apprenant GPU (décisions / s ; échantillons / s) | **17 700 ; 228 000** | — |

**Lecture :**
- Les acteurs sont le goulot. Chaque échantillon peut donc servir plusieurs fois à l'apprenant.
- Une nuit de 3 h en cachée 1024, c'est environ **190 millions de décisions**, soit environ 8,7 millions de donnes. L'auteur cite 35 à 75 millions d'étapes pour ses entraînements : l'ordre de grandeur tient en quelques nuits, peut-être une. Le sens exact de ses « étapes » n'est pas documenté, d'où la prudence.
- La cachée 512 est 3,5 fois plus rapide côté acteurs. Le choix entre 1024 et 512 se fera en arène (ML-03).

## Garde-fous du harnais (testés)

- **Bornes :**
  - 3 h au plus, codé en dur ;
  - arrêt à 6 h quoi qu'il arrive ;
  - `--hours` au-delà de 3 refusé.
- **Démarrage refusé :** sur batterie, à l'état thermique sérieux ou critique, mémoire basse, disque presque plein, fichier `STOP`, tranche déjà en cours.
- **Pendant la tranche :**
  - arrêt propre (SIGINT, puis SIGTERM, puis SIGKILL) sur batterie, à l'état critique, disque presque plein ou fichier `STOP` ;
  - pause de 5 minutes à l'état sérieux ou mémoire basse.
- **Pas de réseau :** la charge tourne dans un bac à sable macOS. Une connexion y échoue (« Operation not permitted »), alors que le GPU Apple reste accessible.
- **Pas de veille :** `caffeinate` l'empêche pendant la tranche seulement.
- **Rien de système :** pas de `sudo`. Écritures dans `~/colver-train/` uniquement. Agent `launchd` dans le compte du propriétaire, activé par lui.
- **Traces :** un relevé par minute (alimentation, état thermique, mémoire, disque) et un résumé par tranche.

## Suite

- **ML-02 · Schémas versionnés et manifeste :**
  - observation de jeu par profil (profil, mode d'atout, annonces, retourne, contrats de tes règles), espace d'actions ;
  - manifeste des poids (profils, schémas, commit du moteur, empreinte, métriques), et fin de la reconnaissance des modèles par la taille de leur fichier.
- **ML-03 · Entraînement :**
  - pont acteurs–apprenant, amorce supervisée, puis DMC par tranches ;
  - après chaque tranche, arène appariée contre les bots P0 et le meilleur modèle précédent, consignée dans `docs/measurements/` ;
  - montée en charge : une première nuit d'1 h, relue ensemble, puis 3 h ;
  - le propriétaire active l'agent `launchd` à ce moment-là.
- **Les enchères** ne sont pas apprises par le réseau de jeu. Leur méthode, distillation de `dd_bid` ou renforcement, sera choisie en ML-03 d'après les premiers résultats du jeu de la carte.

## Limites

- **Thermique :** 5 minutes ne disent rien d'une nuit. La première nuit d'1 h le vérifiera, et les garde-fous couvrent la suite.
- **Taille d'observation :** l'observation de tes règles (ML-02) changera un peu les débits.
- **Modèles existants :** inchangés et toujours valables sous `upstream_legacy` seulement.
