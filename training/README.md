# Entraînement (ML-01)

Outillage d'entraînement des réseaux, **hors du moteur**. Le moteur exécute les poids sur CPU,
sans Python ni GPU, et ne télécharge rien. Décision et mesures : [docs/ml-01-decision.md](../docs/ml-01-decision.md).

## Installation (une fois)

```sh
python3.13 -m venv .venv-train
.venv-train/bin/pip install -r training/requirements.txt
cargo build --release -p colver-core --bin dmc_throughput --bin dmc_forward
```

C'est le seul moment où le réseau sert (PyTorch et NumPy, versions figées).

## Contenu

| Fichier | Rôle |
|---|---|
| `colver_train/model.py` | réseau DMC identique à `dmc_net.rs`, export au format du moteur, manifeste (`write_manifest`, ML-02) |
| `check_export.py` | vérifie qu'un export donne les mêmes valeurs Q dans le moteur, avec et sans manifeste |
| `bench_learner.py` | débit de l'apprenant (GPU Apple et CPU) |
| `ml01_measure.py` | mesure complète de ML-01, sous le harnais |
| `nightly/guards.py` | garde-fous : secteur, état thermique, mémoire, disque |
| `nightly/run_chunk.py` | une tranche bornée et surveillée |
| `nightly/com.colver-fork.train.plist.template` | agent `launchd` nocturne |

## Une tranche

```sh
.venv-train/bin/python training/nightly/run_chunk.py --hours 3 --stop-at 06:00 -- <commande>
```

- **Bornes :** 3 h au plus (`MAX_HOURS`), et arrêt à 6 h quoi qu'il arrive.
- **Ressources :** la moitié des fils (6 sur 12).
- **Pas de réseau :** la charge tourne dans un bac à sable macOS qui refuse toute connexion.
- **Pas de veille :** `caffeinate` empêche la veille pendant la tranche seulement.
- **Démarrage :** refusé sur batterie, à chaud, mémoire basse, disque presque plein, ou si `~/colver-train/STOP` existe.
- **Pendant la tranche :**
  - arrêt propre (la charge sauvegarde) sur batterie, à l'état thermique critique, disque presque plein ou fichier `STOP` ;
  - pause de 5 minutes à l'état sérieux ou mémoire basse.
- **Traces :** `~/colver-train/logs/` (un relevé par minute, sortie de la charge) et `~/colver-train/summaries/` (résumé de la tranche).

Pour arrêter tout de suite : `touch ~/colver-train/STOP` (à retirer pour la tranche suivante).

## Nuit (après ML-03)

L'agent `launchd` n'est utile qu'une fois la commande d'entraînement écrite (ML-03). Le propriétaire l'active lui-même :

```sh
sed -e "s|__REPO__|$PWD|g" -e "s|__HOME__|$HOME|g" -e "s|__WORKLOAD__|<commande ML-03>|" \
    training/nightly/com.colver-fork.train.plist.template > ~/Library/LaunchAgents/com.colver-fork.train.plist
launchctl load ~/Library/LaunchAgents/com.colver-fork.train.plist
```

Pour le désactiver : `launchctl unload ~/Library/LaunchAgents/com.colver-fork.train.plist`.

Pendant la nuit : Mac branché, capot ouvert (capot fermé, macOS se met en veille), session ouverte, écran verrouillé.

## Manifeste (ML-02)

Tout réseau entraîné sous tes règles s'accompagne de `<poids>.manifest` (`write_manifest`) :
- architecture, observation (`play_v2`, 532 nombres) et actions (`play_cards_32`) ;
- taille cachée ;
- profils couverts ;
- taille et empreinte FNV-1a 64 bits des poids ;
- commit du moteur et licence ;
- clés libres `metric.*` et `note.*`.

Le moteur refuse des poids qui ne correspondent pas à leur manifeste. Un bot ne peut déclarer
que les profils que le manifeste couvre. Format : `colver-core/src/ml/manifest.rs`.

