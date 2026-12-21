---
name: portabilite
description: Vérifier que le cœur de jeu et les bots P0 compilent et tournent sur CPU sans CUDA, sans réseau et sans Python, et préparer (sans l'engager) la cible Android ARM64. À utiliser quand on touche aux features Cargo, aux dépendances, à worlds.rs, au chargement de poids ou aux bindings.
---

# Portabilité du moteur

## État connu (commit 244e842)

- `colver-core` : feature par défaut `rand`. `parallel` ajoute rayon. `playgen_gpu` tire
  `candle-core` **avec `cuda`**, `dmc_train` en dépend, `gpu_server` ajoute `tiny_http`/serde.
- `worlds.rs` contient un client HTTP de sidecar écrit sur `std::net::TcpStream` (aucune dépendance),
  compilé avec le cœur. Il n'est utilisé que si une spec TOML choisit `source = "sidecar"` — qui est
  la valeur **par défaut** de `[worlds]`.
- Les poids sont chargés depuis un chemin de fichier (`std::fs`).
- La **bibliothèque** compile sans feature (`--lib --no-default-features`, ticket T-003). Les tests et
  45 des 68 binaires d'outillage exigent `rand` : ne vérifier sans feature que la bibliothèque.
- `playgen_gpu`, `dmc_train` et `gpu_server` ne compilent pas : leurs fichiers source sont absents du miroir.

## Vérifications à lancer

```bash
cargo check -p colver-core --lib --no-default-features
cargo check -p colver-core                       # défaut : rand
cargo check -p colver-core --features parallel
cargo tree -p colver-core -e normal --no-default-features   # aucune dépendance réseau/GPU
```

Cible Android (seulement quand un ticket le demande, lot P2 sinon) :

```bash
rustup target add aarch64-linux-android
cargo check -p colver-core --lib --target aarch64-linux-android --no-default-features --features rand
```

## Règles

1. Aucune nouvelle dépendance dans le chemin de jeu sans exigence écrite. Rien de HTTP, Python,
   CUDA, ni téléchargement dans `engine/`, `search/`, `agent/` hors features optionnelles.
2. Les bots P0 (heuristique, IS-DD avec mondes `uniform` ou `playgen` CPU) doivent fonctionner sans
   aucune feature GPU. Pour un usage produit, une spec de bot ne doit jamais dépendre du sidecar.
3. Chargement de poids : prévoir une API qui accepte des octets fournis par l'hôte, en plus du chemin.
4. Recherche : budget borné (temps ou nombre de mondes), annulable, et toujours un coup légal de secours.
5. Ne pas commencer le pont natif (UniFFI, JNI, module Expo) avant le lot P2 sauf demande explicite.

## Compte rendu

Lister les commandes exécutées, les features testées, et toute dépendance transitive nouvelle.
