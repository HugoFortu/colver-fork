# Règlement maison — Belote, Coinche et Contrée

**Version :** 0.4 — décisions du propriétaire du 21 décembre 2026 ; ARB-01 à ARB-13 résolus (voir §9)  
**Statut :** règles arbitrées. En cas de doute, la politique de repli du §1.1 s'applique. La section §9 prévaut sur les mentions « Proposition ARB-xx » du corps du texte.  
**Destination dans le fork :** `docs/rules/house-rules.md`.

## 1. Référence et profils

Les règles publiques de Belote.com servent de point de départ, et non de spécification contractuelle de ce jeu. Les choix explicites du propriétaire prévalent, notamment l'absence de transfert des annonces chutées et de revalorisation automatique du contrat. Il s'agit de profils maison, pas de profils certifiés FFB ni d'une reproduction exacte de Belote.com.

| Profil | Famille | Suites/carrés | Modes | Contrats |
|---|---|---|---|---|
| upstream_legacy | Colver non modifié | comportement historique | historique | historique |
| house_classic | classique | désactivés par défaut | couleur | prise |
| house_classic_announcements | classique | activés | couleur | prise |
| house_coinche | coinche | activés par défaut | couleur, TA, SA | points, capot, générale |
| house_contree | contrée | désactivés par défaut | couleur ; TA/SA à confirmer (ARB-06) | points, capot, générale |

Score cible maison : 1000 par défaut (choix initial explicite), personnalisable notamment 501, 701, 1500 ou 2000. Activation des annonces, TA/SA et générale seulement dans les configurations prises en charge. La configuration et sa version restent fixes pour tout le match.

### 1.1 Politique de repli (décision du propriétaire, 21 décembre 2026)

Quand une règle de jeu ou de score n'est pas spécifiée ici, ou laisse un doute, on applique dans cet ordre :

1. les choix explicites de ce règlement, et leur cohérence interne (une règle validée ou une fixture chiffrée l'emporte sur une source extérieure) ;
2. la règle la plus commune, d'après le corpus sourcé de `docs/rules-survey/` ;
3. les règles publiques de Belote.com (§10).

Toute règle ajoutée ainsi est écrite dans ce document avec sa source, et signalée au propriétaire, qui peut la changer. Elle n'est jamais appliquée silencieusement dans le code sans être écrite ici.

### 1.2 Options par profil (RUL-01)

Options qu'un match peut choisir à sa création. Toute autre combinaison est refusée avec une erreur
qui nomme l'option, jamais ignorée (cahier §4.2). La configuration est fixe pour tout le match.

| Profil | Suites/carrés | TA/SA | Générale | Score cible |
|---|---|---|---|---|
| upstream_legacy | non | non | non | 2000 seulement |
| house_coinche | oui (défaut) ou non | oui (défaut) ou non | oui (défaut) ou non | 501, 701, 1000 (défaut), 1500, 2000 |
| house_contree | non | non | ⚠ oui (défaut) ou non | idem |
| house_classic | non | non | non | idem |
| house_classic_announcements | oui (imposé) | non | non | idem |

Sources : tableau du §1 (suites/carrés « activés par défaut » en coinche, « désactivés par défaut »
en contrée et classique ; modes et contrats par famille), ARB-06 (ni TA/SA ni annonces en contrée
maison), cahier §4.2 (options d'interface : cible, suites/carrés, TA/SA, générale ; pas de TA/SA ni
de générale en classique ; cibles « 1000 par défaut, 501/701/1500/2000 disponibles », lue comme une liste fermée malgré le « notamment » du §1). En classique, avec ou sans annonces sont deux profils distincts plutôt
qu'une option. ⚠ Générale en contrée : le §1 la liste parmi les contrats et ARB-06 lui donne une
prime, sans dire si elle est désactivable ; retenue comme option activée par défaut, comme en coinche.
Son score en contrée est fixé par ARB-16.

## 2. Distribution et valeur

Quatre joueurs, deux équipes opposées, 32 cartes uniques. Sens horaire, donneur initial aléatoire, rotation à gauche à chaque donne y compris annulée, première parole et premier pli à gauche du donneur (proposition de référence ; voir ARB-07 pour générale). Coinche/contrée : distribution 3 + 2 + 3. Classique : cinq cartes chacun, retourne, premier tour prise/passe pour la couleur retournée ; si tous passent, deuxième tour avec choix d'une autre couleur ou passe. Si tous passent à nouveau, annuler. Le preneur reçoit la retourne et deux cartes, les trois autres trois cartes chacune.

| Mode | A | 10 | R | D | V | 9 | 8 | 7 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Atout couleur | 11 | 10 | 4 | 3 | 20 | 14 | 0 | 0 |
| Hors atout | 11 | 10 | 4 | 3 | 2 | 0 | 0 | 0 |
| TA | 6 | 5 | 3 | 1 | 14 | 9 | 0 | 0 |
| SA | 19 | 10 | 4 | 3 | 2 | 0 | 0 | 0 |

Force : atout et TA V > 9 > A > 10 > R > D > 8 > 7 ; hors atout et SA A > 10 > R > D > V > 9 > 8 > 7. Total des cartes 152 pour chacun des modes, dix de der 10, donc P_A + P_B = 162 avant bonus. En TA/SA, seule la couleur demandée peut gagner. Le gagnant d'un pli entame le suivant.

## 3. Enchères (validées)

BID-01 à BID-11 : enchères chiffrées 80 à 160 par 10 ; capot supérieur (250 coinche, 260 contrée), générale supérieure à 500 ; chacun parle à son tour ; passe n'interdit pas de revenir ; surenchère strictement supérieure, même montant interdit quelle que soit la couleur ; interdiction de surenchérir sur sa propre enchère sans enchère intermédiaire d'un autre joueur. Quatre passes initiales annulent la donne ; trois passes consécutives après un contrat terminent les enchères.

Coinche/contrée uniquement au tour d'un adversaire du dernier preneur. Après coinche, aucune surenchère ordinaire ; seuls le preneur et son partenaire peuvent surcoincher ou accepter ; surcoinche met immédiatement fin aux enchères. Proposition ARB-01 : proposer la réponse aux deux dans l'ordre horaire à partir du coincheur, terminer si les deux acceptent. Multiplicateurs 1/2/4.

Capot annoncé : huit plis de l'équipe preneuse. Générale annoncée : huit plis du déclarant seul ; un pli du partenaire fait échouer le contrat. Détecter séparément les huit plis d'une équipe et les huit plis d'un joueur quelconque (y compris partenaire du preneur).

Générale (décisions ARB-10 et ARB-11) : une générale ne peut être ni coinchée ni surcoinchée, son multiplicateur est donc toujours 1. Annoncer une générale clôt immédiatement les enchères : aucun autre joueur ne parle ensuite.

## 4. Jouer une carte (PLAY-01 à PLAY-09, validées)

Ordre de décision pour un atout de couleur :

1. Si la couleur demandée est disponible, fournir. Si c'est l'atout, monter sur le plus haut atout déjà joué si possible, partenaire compris. Sinon fournir librement dans la couleur demandée.
2. Si la couleur demandée est absente et l'adversaire est maître : couper si un atout est disponible ; surcouper si possible ; sinon sous-couper obligatoirement si un atout est disponible. Sans atout, défausser librement.
3. Si la couleur est absente et le partenaire est maître : défausse autorisée. En choisissant de couper, monter sur le plus haut atout déjà joué si possible ; sinon un atout inférieur reste autorisé selon la formulation validée « s'il joue atout il doit monter si possible ».
4. Si le joueur entame, toute carte de sa main est légale.

TA : fournir et monter dans la couleur demandée si possible, partenaire compris ; sinon défausser librement. SA : fournir si possible sans obligation de monter ; sinon défausser librement.

Le moteur interdit les actions illégales sans mutation ; aucune pénalité de tournoi pour une action refusée.

## 5. Annonces (ANN-01 à ANN-06 et hiérarchie validée)

Rangs naturels pour les suites : 7, 8, 9, 10, V, D, R, A. Détecter toutes les combinaisons dans la main complète, chevauchements autorisés ; ne pas retirer une carte d'une suite parce qu'elle appartient à un carré.

| Combinaison | Points |
|---|---:|
| Carré V | 200 |
| Carré 9 | 150 |
| Carré A, 10, R, D | 100 |
| Suite de 5 à 8 | 100 |
| Suite de 4 | 50 |
| Suite de 3 | 20 |
| Carré 7/8 | interdit |

Proposition ARB-02 : même barème des carrés dans tous les modes, dont SA (ancienne spécification envisageait un barème SA différent ; aucun arbitrage explicite).

Comparer d'abord la valeur, puis carré > suite à 100 points, puis carré A > 10 > R > D ; pour les suites de même valeur, hauteur finale, puis priorité à la couleur d'atout si atout couleur ; les longueurs 5 à 8 ne départagent pas. En TA/SA aucune priorité de couleur. Proposition ARB-03 : si suites de même force au sein d'une main, choisir une seule, au choix parmi les ex æquo ; une annonce inférieure ne peut pas être déclarée à la place de la meilleure.

Une seule annonce par joueur, facultative : meilleure combinaison ou renonciation. Belote distincte. Proposition ARB-03 (timing) : déclarer ou renoncer avant de jouer sa première carte ; résolution lorsque les quatre ont déclaré ou renoncé ; révélation des seules combinaisons retenues, avant le deuxième pli. Vérifier ce timing avant d'entraîner les bots. Pas de comparaison des annonces secrètes dans une observation individuelle.

Attribution : si une équipe a une annonce strictement supérieure, elle valide toutes ses annonces et l'autre aucune. Égalité des meilleures annonces entre équipes : seules les annonces de force maximale à égalité sont retenues, y compris si plusieurs joueurs les possèdent ; les annonces plus faibles sont perdues. Ce choix explicite est une règle maison.

## 6. Belotes (validées)

Roi et dame d'une même couleur chez un même joueur : 20 points à l'atout couleur, chaque couleur indépendamment en TA (max 80 sur l’ensemble de la donne (éventuellement chez un seul joueur)), aucune en SA. Bonus indépendant des autres annonces, protégé pour l'équipe perdante même en chute ou contrat multiplié. Proposition ARB-04 : détection assistée automatique, événements belote puis rebelote lors du jeu de la première puis deuxième carte du couple, dans n'importe quel ordre.

## 7. Score : définitions et politiques

P_T, P_D = points de plis des preneurs et défenseurs, dix de der inclus ; somme 162. A_T, A_D = annonces validées après comparaison, B_T, B_D = belotes. C = valeur initiale du contrat (points, 250/260, 500) ; M = 1, 2 ou 4. Toujours entiers exacts. La validation d'objectif est distincte du score crédité. Aucun contrat automatiquement revalorisé si capot/générale non annoncé. Ne jamais confondre détection du résultat et bonus contractuel.

### 7.1 Coinche

- Contrat en points réussi si P_T >= 82 ET P_T + A_T + B_T >= C (annonces/belote aident, mais ne remplacent pas 82). Capot et générale : objectif en plis, sans seuil numérique additionnel.
- Succès ordinaire : T = P_T + C + A_T + B_T ; D = P_D + A_D + B_D.
- Succès coinché/surcoinché : T = M × (P_T + C + A_T + B_T) ; D = B_D. **ARB-05** : sort de A_D non confirmé ; proposition de les perdre (pas de transfert). Ne pas figer ce cas avant validation.
- Chute : T = B_T ; D = M × (162 + C + A_D + B_D + prime_defense). A_T est perdu, non transféré (décision explicite). En cas de capot défense, prime_defense = 90, sinon 0. Assiette de multiplication de la prime défensive à confirmer ARB-05.
- Capot preneur : les huit plis valent 162 avant contrat ; contrat capot réussi = 412 hors bonus. Capot spontané sur 100 = 262 hors bonus. Générale spontanée détectée, y compris si réalisée par le partenaire ; contrat initial conservé. Pour la générale annoncée, proposition ARB-07 : même base 162, donc 662 hors bonus ; pas de prime spécifique non confirmée.
- Égalité des plis 81/81 : chute, même si les bonus font atteindre C.

### 7.2 Contrée

- Enchères mêmes principes que coinche, capot 260. Contrat en points : P_T + B_T >= C, sans seuil indépendant de 82 ; annonces ordinaires désactivées par défaut.
- Succès non contré : points réalisés et belote, sans ajouter C (validé, exemple 112).
- D'après le texte de référence, un succès contré ajoute deux fois la valeur du contrat aux points réalisés ; la chute non contrée donne 162 à la défense. Proposition ARB-06 à confirmer : T = P_T + M × C + B_T pour M > 1, D = B_D ; chute T = B_T, D = 162 + B_D + M × C pour M > 1. Ne pas assimiler cette assiette à celle de la coinche. Succès ordinaire D = P_D + B_D ; chute ordinaire D = 162 + B_D.
- Le texte de référence indique 100 pour le dernier pli en capot et 350 en générale soit respectivement 252 et 502 en points de plis augmentés, hors belote. Proposition ARB-06 : ces bonus en contrée s'ajoutent aux points de plis de base, y compris si non annoncés ; préciser leur application sur chute, surcontrée et générale du partenaire. Ne pas revaloriser C automatiquement.
- ARB-06 : TA/SA et éventuels carrés/suites dans ce profil, traitement du litige à 81/81 lorsque la belote permettrait de satisfaire C.

### 7.3 Belote classique (avec/sans annonces)

- Réussite : P_T >= 82, toujours, même en présence d'une belote adverse. Annonces non comptées pour la réussite. Litige 81/81 : chute, sans report.
- Succès : T = P_T + B_T + A_T + bonus_capot ; D = P_D + B_D + A_D. Capot traditionnel 252 points, soit +90. Pas de contrat annoncé ajouté.
- Chute : T = B_T ; D = 162 + B_D + A_D + bonus_capot_defense. Proposition ARB-08 : appliquer la non-transmission des annonces aussi à la classique avec annonces (écart à Belote.com), et attribuer +90 à la défense si capot.
- ARB-08 : pas de prime de générale en classique, puisqu'elle n'est pas un contrat de cette famille ; détecter éventuellement à titre statistique.

### 7.4 Fin de match

Score cumulé exact, atteindre ou dépasser la cible à la fin d'une donne ; si les deux équipes franchissent le seuil, plus haut total gagne. En cas d'égalité, vainqueur de la dernière donne (référence retenue). ARB-09 : déterminer le vainqueur de la donne quand les deux scores crédités sont identiques ; proposition équipe ayant rempli son objectif ou défense si chute. Aucun score lors d'une donne annulée.

## 8. Fixtures chiffrées de référence

Notation T/D, P/A/B répartis par équipe ; points de plis incluent le 10 de der. Ce sont des fixtures de scoring (pas des mains complètes), à compléter en CFN pour tests end-to-end ; pas de prétention à des tests exécutés.

| ID | Profil | Contrat ; P ; A ; B ; M ; résultat spécial | Score T/D attendu |
|---|---|---|---|
| S01 | Coinche | 100 ; 112/50 ; 0/0 ; 0/0 ; 1 | 212/50 |
| S02 | Coinche | 100 ; 92/70 ; 0/0 ; 0/0 ; 1 | 0/262 |
| S03 | Coinche | 120 ; 100/62 ; 20/0 ; 0/0 ; 1 | 240/62 |
| S04 | Coinche | 80 ; 80/82 ; 20/0 ; 0/0 ; 1 | 0/242 |
| S05 | Coinche | 100 ; 110/52 ; 0/0 ; 20/0 ; 2 | 460/0 |
| S06 | Coinche | 100 ; 112/50 ; 0/0 ; 0/20 ; 4 | 848/20 |
| S07 | Coinche | 120 ; 90/72 ; 20/0 ; 0/0 ; 2 | 0/564 |
| S08 | Coinche | 110 ; 90/72 ; 0/0 ; 20/0 ; 1 | 220/72 |
| S09 | Coinche | 100 ; 81/81 ; 20/0 ; 0/0 ; 1 | 0/262 |
| S10 | Coinche | Capot 250 ; 162/0 ; 0/0 ; 0/0 ; 1 ; équipe T 8 plis | 412/0 |
| S11 | Coinche | 100 ; 162/0 ; 0/0 ; 0/0 ; 1 ; capot spontané | 262/0 |
| S12 | Coinche | 100 ; 0/162 ; 0/0 ; 0/0 ; 1 ; défense 8 plis | 0/352 |
| S13 | Coinche | 100 ; 162/0 ; 0/0 ; 0/0 ; 1 ; partenaire T 8 plis | 262/0 ; générale détectée |
| S14 | Contrée | 100 ; 112/50 ; 0/0 ; 0/0 ; 1 | 112/50 |
| S15 | Classique | prise ; 82/80 ; 0/0 ; 0/20 ; 1 | 82/100 ; contrat réussi |
| S16 | Coinche | 100 ; 90/72 ; 0/0 ; 0/20 ; 1 | 0/282 |
| S17 | Coinche | 100 ; 112/50 ; 0/0 ; 0/0 ; 2 | 424/0 |

Tests complémentaires : annonces tierces de même force dans chaque équipe sans annonce supérieure ; deux cents égaux + tierce inférieure chez un partenaire → 100/100, tierce non validée ; suite longue et courte à hauteur égale ; quatre belotes TA, zéro SA ; contrat de générale dont un pli est gagné par le partenaire → chute ; donne annulée ; cohérence des masques PLAY-01 à 09 et rotation.

## 9. Arbitrages

Tous les arbitrages sont résolus. ARB-10 à ARB-13 ont été tranchés directement par le propriétaire ; ARB-14 à ARB-16 ont été ajoutés par la politique de repli (ANN-02, ANN-03, CON-01). ARB-01 à ARB-09 ont été résolus le 21 décembre 2026 par la politique de repli du §1.1 : chaque ligne indique la source retenue. Ils restent révisables par le propriétaire ; les lignes marquées ⚠ sont celles où le choix est le moins appuyé ou s'écarte d'une source.

| ID | Décision | Source |
|---|---|---|
| ARB-01 | Après une coinche, seuls le preneur et son partenaire parlent, dans l'ordre horaire à partir du coincheur ; chacun accepte (passe) ou surcoinche. Le partenaire du coincheur n'a pas de tour. Les enchères se terminent quand les deux ont accepté, ou dès la surcoinche. | FFB contrée 2016 §4.2.3, seule source qui tranche ; conforme à la proposition |
| ARB-02 | ⚠ Carrés : barème couleur (V 200, 9 150, A/10/R/D 100) à l'atout couleur et en TA. En SA : A 200, 10 150, R/D/V/9 100. Carrés de 7 et 8 interdits partout. | FFB, variante SA/TA, seule source qui en parle. **Remplace la proposition** « même barème en SA ». |
| ARB-03 | Une seule annonce par joueur, facultative : la meilleure combinaison de sa main ou rien. Entre combinaisons de même force dans une main, le joueur en choisit une (le résultat est identique). Déclaration de la nature avant de jouer sa première carte ; comparaison quand les quatre joueurs ont déclaré ou renoncé, à la fin du premier pli ; seules les combinaisons retenues sont montrées, au début du deuxième pli. | Belote.com (une annonce par joueur, avant sa première carte) ; usage FFB (annoncer au premier pli, montrer au second) ; conforme à la proposition |
| ARB-04 | Belote et rebelote détectées et annoncées automatiquement, sans action du joueur, au moment où il joue la première puis la seconde carte du couple, dans n'importe quel ordre. | Annonce obligatoire, unanime dans le corpus ; conforme à la proposition |
| ARB-05 | (a) Victoire du preneur coinchée ou surcoinchée : les annonces de la défense sont perdues (D = B_D). (b) La prime de capot défense (90) est dans l'assiette multipliée : D = M × (162 + C + A_D + B_D + 90). (c) ⚠ La belote de la défense est multipliée en cas de chute, comme dans la formule du §7.1. | (a) consensus « le gagnant prend tout » et principe maison de non-transfert ; (b) et (c) cohérence avec la formule validée et la fixture S05, où la belote est multipliée. La règle la plus commune laisse la belote hors multiplicateur ; le règlement maison a choisi l'inverse. |
| ARB-06 | Contrée : contrée réussie T = P_T + M × C + B_T, D = B_D ; contrée chutée T = B_T, D = 162 + M × C + B_D, avec M = 2 ou 4. Le dernier pli vaut 100 sur un capot et 350 sur une générale réalisés par le camp preneur, annoncés ou non ; ces primes ne s'appliquent qu'aux points de plis (P_T), sans revaloriser C ; en chute la défense marque 162 fixe. Litige 81/81 : chute, même si la belote permettait d'atteindre C. Pas de TA/SA ni d'annonces (suites/carrés) en contrée maison. | Belote.com (formules contrées, litige) ; définition commune de la contrée (sans TA/SA, sans annonces : Wikipédia, FFB). ⚠ La générale réalisée par un joueur du camp preneur compte pour la prime de 350, sans source précise. |
| ARB-07 | Générale : ⚠ le déclarant entame le premier pli. Valeur C = 500, base 162 : générale réussie T = 162 + 500 + A_T + B_T = 662 hors bonus. Générale chutée : D = 162 + 500 + A_D + B_D, T = B_T. Multiplicateur toujours 1 (ARB-10). Aucune autre prime. | Valeur 500 : consensus du corpus. Entame : seules sources explicites (ange.heureux, Pagat « may have the right to lead ») ; Wikipédia cite aussi la variante inverse. |
| ARB-08 | Classique avec annonces : ⚠ en chute, les annonces du preneur sont perdues (pas de transfert) ; capot de la défense : +90 (252) ; pas de générale en classique, détection statistique seulement. | Non-transfert : principe maison du §1, étendu à la classique. **Belote.com transfère** les annonces à l'adversaire en chute et au camp capot : écart assumé. Capot 252 : Belote.com et belote classique FFB. |
| ARB-09 | Égalité de score total en fin de match : le vainqueur de la dernière donne gagne. Si cette donne est elle-même à égalité de points crédités : le preneur si son contrat est réussi, la défense s'il a chuté. | Belote.com (vainqueur de la dernière manche) ; pour le second cas, corpus muet : proposition initiale retenue |
| ARB-10 | La générale ne se coinche pas et ne se surcoinche pas. | Propriétaire |
| ARB-11 | La générale clôt immédiatement les enchères. | Propriétaire |
| ARB-12 | Aucun plafond de score par donne. | Propriétaire |
| ARB-13 | Fork assumé : `master` est la ligne principale du fork et conserve l'historique upstream ; travail sur branches thématiques fusionnées par PR ; correctifs upstream repris au cas par cas. | Propriétaire |
| ARB-14 | Entre deux carrés de même valeur, le plus fort est celui du rang le plus haut dans l'ordre hors atout A > 10 > R > D > V > 9 : à l'atout couleur et en TA, A > 10 > R > D (les carrés à 100) ; en SA, R > D > V > 9. | Politique de repli, niveau 1 (cohérence) : le §5 écrit « carré A > 10 > R > D », qui est l'ordre hors atout du §2, et le §2 donne ce même ordre au SA. Aucune source de `docs/rules-survey/` ne traite l'ordre des carrés à 100 en SA. Ajouté par ANN-02 le 29/12/2026. |
| ARB-15 | La « nature » déclarée au premier pli (ARB-03) est la seule catégorie de l'annonce : tierce, cinquante, cent (suite de 5 à 8 cartes) ou carré. Ni la hauteur, ni la couleur, ni le rang du carré ne sont dits avant la résolution. Ne rien annoncer et renoncer se disent de la même façon : « pas d'annonce ». | Politique de repli, niveau 2 (règle la plus commune) : FFB coinche §8.2, « chacun des joueurs annonce simplement la nature de son ou ses annonce(s) », reprise par la plupart des sources (`docs/rules-survey/matrices/encheres.md` §12c). « Pas d'annonce » commun aux deux cas : renoncer à une annonce ne doit rien apprendre aux autres joueurs (§5, pas de comparaison des annonces secrètes). |
| ARB-16 | Contrée, générale annoncée : réussie si le déclarant fait seul les huit plis (ARB-07), elle marque T = 502 + B_T (points de plis avec le dernier pli à 350, sans ajouter C), D = B_D ; chutée, T = B_T et D = 162 + B_D. Jamais contrée (ARB-10), donc M = 1. Capot annoncé (C = 260) : formules d'ARB-06 telles quelles, le dernier pli à 100 (252) en réussite. | Politique de repli, niveau 1 (cohérence) : formules d'ARB-06 avec M = 1, critère d'ARB-07, ARB-10. Niveau 3 (Belote.com) pour la valeur de la générale et la prime : « 260 (capot), 500 (générale) », « pour une générale, le dernier pli rapporte 350 points » (`docs/rules-survey/matrices/encheres.md`). |

### 9.1 Fixtures complémentaires issues de ces arbitrages

Même notation qu'au §8.

| ID | Profil | Contrat ; P ; A ; B ; M ; résultat spécial | Score T/D attendu |
|---|---|---|---|
| S18 | Coinche | Générale ; 162/0 ; 0/0 ; 0/0 ; 1 ; déclarant 8 plis | 662/0 |
| S19 | Coinche | Générale ; 162/0 ; 0/0 ; 0/0 ; 1 ; un pli gagné par le partenaire | 0/662 |
| S20 | Coinche | 100 ; 0/162 ; 0/0 ; 0/0 ; 2 ; défense 8 plis | 0/704 |
| S21 | Coinche | 100 ; 120/42 ; 0/50 ; 0/0 ; 2 ; meilleure annonce à la défense | 440/0 |
| S22 | Contrée | 100 ; 112/50 ; — ; 0/0 ; 2 | 312/0 |
| S23 | Contrée | 100 ; 70/92 ; — ; 20/0 ; 4 | 20/562 |
| S24 | Contrée | 80 ; 81/81 ; — ; 0/0 ; 1 ; litige | 0/162 |
| S25 | Contrée | 100 ; 252/0 ; — ; 0/0 ; 1 ; capot non annoncé | 252/0 |

Tests complémentaires : carré d'as en SA = 200 et carré de valets en SA = 100 ; après une coinche, le partenaire du coincheur n'est jamais joueur actif ; après une générale, la phase d'enchères est terminée et le déclarant est le premier joueur.

## 10. Sources comparatives

- https://gameduell.helpshift.com/hc/fr/16-belote-com---belote-coinche/faq/1053-classic-belote/
- https://gameduell.helpshift.com/hc/fr/16-belote-com---belote-coinche/faq/1055-belote-with-melds/
- https://gameduell.helpshift.com/hc/fr/16-belote-com---belote-coinche/faq/1054-coinche/
- https://gameduell.helpshift.com/hc/fr/16-belote-com---belote-coinche/faq/1056-contree/

Le règlement maison prévaut quand il déroge explicitement aux sources ; aucune ressource graphique, code ou interface de Belote.com ne doit être reproduite.
