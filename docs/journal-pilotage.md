# Journal de pilotage

Déroulé des tickets menés en autonomie depuis le 29 décembre 2026 : branche, PR, état de la CI,
fusion dans master, et surtout les **imprévus** (CI en échec, conflits, quota GitHub Actions,
rebase difficile, écart avec le texte d'un ticket). Les choix techniques restent dans
`docs/journal-technique.md`, les règles dans `docs/rules/house-rules.md` §9.

Règle de conduite, fixée par le propriétaire le 29/12/2026 : coder le ticket, pousser, ouvrir la
PR, vérifier la CI sur GitHub, fusionner soi-même dans master si tout est vert, puis enchaîner sur
le ticket suivant. S'arrêter et demander seulement pour créer un nouveau ticket ou en cas de point
bloquant. Jamais de fusion avec une CI rouge ou absente.

Une PR ne peut pas consigner sa propre fusion : l'entrée d'un ticket est complétée (CI, fusion)
dans la branche du ticket suivant.

## Entrées

### 29/12/2026 · Mise en place
- PR #28 (TRU-05 et ajout du ticket TRU-07) : déjà fusionnée par le propriétaire (149fda8), CI
  verte (« Rust — check & tests », « La roue se construit, et sans le site »).
- TRU-07 rebasé sans conflit sur master (149fda8).
- `master` n'a pas de protection de branche : la fusion par `gh pr merge` ne demande pas de revue.

### TRU-07 · Joueurs heuristiques et croyances en TA/SA
- Branche `feat/trump-modes-players`. Tests locaux : moteur 485 réussis / 0 échec / 56 ignorés,
  session 68 réussis.
- Écart avec le texte du ticket : `game_replay` ne suit pas le plafond TA (voir
  `docs/journal-technique.md`, section TRU-07).
- PR #29 : CI verte (« Rust — check & tests » ~25 min, « La roue se construit » 53 s), fusionnée
  le 29/12/2026 (8ede909).

### TRU-06 · Heuristique d'enchères TA/SA
- Branche `feat/trump-modes-bid-heuristics`, partie de TRU-07 puis rebasée sur master après la
  fusion de #29, sans conflit.
- Imprévu de périmètre : les bots, la boucle de l'arène et la session ne parlaient qu'au schéma
  d'enchères v1 (43 actions). Annoncer TA/SA demande de faire passer des indices v2 du joueur
  jusqu'à la boucle de match. Le travail est fait dans ce ticket, sans en créer un nouveau.
- Tests locaux : moteur 491 réussis / 0 échec / 56 ignorés (corpus compris), session 69, tests
  Python de la session 8.
- Imprévu de test : la main « longue couleur à pique » d'un test valait aussi SA 110 (V9A10R♠ +
  A♥), ce qui se défend ; remplacée par une main nettement couleur. Maxi annonçait 120 cœur avec
  V9 secs et quatre valets : à montant égal, la couche choisit désormais TA/SA.
- Mesure en arène rejouée sur le commit propre (bc633b6), résultats identiques au premier passage.

- PR #30 : CI verte (« Rust — check & tests » 9 min 28 s, « La roue se construit » 1 min 2 s),
  fusionnée le 29/12/2026 (3590e16).

### ANN-01 · Détection des combinaisons d'annonces
- Branche `feat/announcements-detection`, partie de TRU-06 avant sa fusion puis rebasée sur
  master (3590e16), sans conflit. Tests locaux : moteur 494 réussis / 0 échec / 56 ignorés.
- Imprévu mineur : `Suit` n'implémente pas `Hash`, la dérivation a été retirée de `Combination`.
- PR #31 : CI verte (« Rust — check & tests » 9 min 16 s, « La roue se construit » 1 min),
  fusionnée le 29/12/2026 (5c33711).

### ANN-02 · Comparaison et attribution des annonces
- Branche `feat/announcements-compare`, partie d'ANN-01 avant sa fusion puis rebasée sur master
  (5c33711), sans conflit. Tests locaux : moteur 497 réussis / 0 échec / 56 ignorés.
- **Règle ajoutée par la politique de repli, à valider par le propriétaire : ARB-14** (ordre des
  carrés de même valeur, A > 10 > R > D > V > 9 ; en SA, R > D > V > 9).
- Imprévu de test : un de mes attendus était faux (en SA, un carré de 9 vaut 100 et bat un cent ;
  la suite à carreau finissait au roi, pas au 10). Corrigé dans le test, pas dans le code.
