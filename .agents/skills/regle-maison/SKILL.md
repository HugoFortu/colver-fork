---
name: regle-maison
description: Procédure pour implémenter ou modifier une règle de jeu (légalité des cartes, enchères, contrats, annonces, belote, score, fin de match) derrière un profil Ruleset, sans casser upstream_legacy. À utiliser pour tout ticket ENG-xx/EXT-xx qui change le comportement du moteur.
---

# Implémenter une règle maison

## Avant d'écrire du code

1. Identifier la règle exacte dans `docs/rules/house-rules.md` : son identifiant (PLAY-xx, BID-xx,
   ANN-xx, fixture Sxx) et le profil concerné (`house_coinche`, `house_contree`, `house_classic`…).
2. Vérifier les arbitrages du §9 de `house-rules.md` (ARB-01 à ARB-13, tous résolus au 21/12/2026) : ils
   priment sur les mentions « Proposition ARB-xx » du corps du texte. Si un cas n'est couvert nulle part,
   appliquer la politique de repli du §1.1 (cohérence du règlement, puis règle la plus commune dans
   `docs/rules-survey/`, puis Belote.com), **écrire** la règle et sa source au §9 avant de coder, et la
   signaler dans le compte rendu. Si rien ne permet de conclure, écrire le cas en test
   `#[ignore = "à arbitrer : …"]` et demander.
3. Lire la ligne correspondante dans `docs/analyse-ecarts-regles-maison.md` : comportement actuel,
   fichiers touchés, conséquences sur le solveur et les modèles.
4. Lire le code actuel de la règle et ses tests existants. Ils décrivent `upstream_legacy`.

## Écrire les tests d'abord

- **Légalité** : un état construit à la main (mains explicites, pli en cours) et le masque exact
  attendu, pas seulement « contient / ne contient pas ». Couvrir le cas où le profil diffère de
  `upstream_legacy` et montrer que `upstream_legacy` garde l'ancien masque.
- **Score** : tests tabulés à partir des fixtures S01–S25 (contrat, P, A, B, M, résultat spécial →
  score T/D attendu). Une fixture du règlement ne se modifie jamais pour faire passer un test : si
  elle semble fausse, s'arrêter et demander.
- **Enchères** : séquence d'actions → phase, joueur actif, contrat final, actions légales à chaque pas.
- **Propriétés** : pour le profil modifié, simuler au moins quelques milliers de donnes aléatoires
  (32 cartes conservées, 8 plis de 4 cartes, masque jamais vide hors fin de donne, total des points
  de plis = 162).

## Implémenter

- La règle se branche sur le `Ruleset` du match (politique nommée), jamais sur une constante
  globale ni sur un booléen dispersé. Pas de combinaison arbitraire : un profil non prévu est rejeté
  à la construction.
- Le score reste en un seul endroit (`engine/scoring.rs` ou son successeur). Il distingue : points
  de plis, critère de réussite, valeur du contrat, points crédités, et produit un `ScoreBreakdown`.
- Entiers exacts, aucun arrondi.
- Respecter le budget `GameState` ≤ 96 octets ; si un champ est ajouté, lancer le benchmark avant/après.
- Une action illégale ne modifie rien (état, RNG, historique) et renvoie une erreur explicite.

## Vérifier et rendre compte

1. `cargo test -p colver-core` complet, qui inclut le corpus `legacy_corpus` : les tests `upstream_legacy` existants passent sans
   changement d'attendu.
2. Si `play.rs`, `state.rs` ou `search/` ont changé : `cargo run -p colver-core --bin bench --release`
   et comparaison avec la baseline.
3. Dans le compte rendu, dire explicitement :
   - si l'ensemble des coups légaux ou le barème a changé pour un profil, ce qui **périme** les
     valeurs DD, pools et modèles de ce profil ;
   - quels encodages ML sont touchés (taille d'observation, espace d'actions) ;
   - quels cas restent en attente d'arbitrage.
