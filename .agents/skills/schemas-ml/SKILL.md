---
name: schemas-ml
description: Procédure pour toute modification touchant les encodages d'actions ou d'observations (enchères 43 actions, observations bid/DMC/belief/playgen), le chargement de poids, l'export de modèles ou un pipeline d'entraînement. Rappelle la compatibilité des modèles existants, le versionnage et l'interdiction des campagnes longues sans validation.
---

# Schémas et modèles ML

## Ce qui existe

- Enchères : 43 actions (`engine/bidding.rs`) — passe, 36 enchères couleur, 4 capots, coinche, surcoinche.
- Enchères, schéma v2 (`engine/bid_schema.rs`, ACT-01) : 69 actions, masque `BidMask` (`u128`) ; indices 0–42 identiques au v1, puis TA/SA, capots TA/SA, générales. Aucun modèle ne l'utilise encore.
- Jeu : 32 actions (indice de carte).
- Observations de plusieurs versions : enchères 108/110/113/117, DMC 411/415, croyances 304/330/380,
  playgen (vocabulaire de tokens). Certaines versions sont **détectées par la taille du fichier de
  poids** (`agent/models.rs`) : ajouter une dimension peut faire charger un mauvais modèle sans erreur.
- Tous les modèles publiés ont été entraînés sous `upstream_legacy` (4 atouts couleur, barème historique).

## Règles

1. **Ne pas déplacer un indice existant.** Les nouvelles actions (TA, SA, générale, annonces, prise
   classique) s'ajoutent après les anciennes ou dans un espace d'actions distinct, versionné
   (`action_schema`).
2. **Versionner explicitement** `observation_schema`, `action_schema`, `ruleset_schema` ; un modèle
   porte un manifeste (profils couverts, schémas, commit moteur, hash, licence, métriques). Plus de
   détection par taille pour les nouveaux formats.
3. **Profil encodé** : si une observation sert plusieurs profils, le profil effectif fait partie de
   l'entrée. Un modèle `upstream_legacy` n'est jamais utilisé pour un profil maison sans évaluation
   en arène sur ce profil.
4. **Masque issu du moteur** uniquement ; jamais d'argmax sur un masque vide.
5. **Invariance d'information** testée : mêmes informations visibles → même observation.
6. **Aucune campagne longue** (> 10 min, ou des millions d'étapes) sans validation du propriétaire et
   gel des règles du profil. Les benchmarks courts (5–10 min) sont autorisés s'ils sont demandés.
7. **Matériel** : pas de GPU NVIDIA. `candle-core` est déclaré avec `features = ["cuda"]` derrière
   `playgen_gpu` / `dmc_train` ; ces features ne compilent pas sur Mac ni AMD. Tout travail
   d'entraînement commence par un build CPU (ou Metal) sans CUDA — voir skill `portabilite`.
8. Les bots P0 sont heuristiques et par recherche ; le neuronal est P1 et ne doit bloquer aucun lot P0.

## Compte rendu

Indiquer pour chaque modèle existant : toujours compatible, compatible seulement sous
`upstream_legacy`, ou invalidé — avec la raison (dimension, sémantique d'action, règle de jeu).
