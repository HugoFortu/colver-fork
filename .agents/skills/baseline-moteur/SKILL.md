---
name: baseline-moteur
description: Établir, rejouer ou comparer la baseline reproductible du moteur (tests Rust, benchmark release, bindings Python, scénario seedé) et consigner les résultats. À utiliser pour ENG-00, avant/après un changement de performance, et pour vérifier qu'upstream_legacy n'a pas bougé.
---

# Baseline du moteur

## Environnement à noter systématiquement

- Commit (`git rev-parse HEAD`) et état de l'arbre (`git status --short`).
- `rustc --version`, `cargo --version`, OS et architecture, modèle de machine si connu.
- Si `cargo` est introuvable : `PATH=/opt/homebrew/opt/rustup/bin:$PATH` (rustup Homebrew est keg-only).

## Commandes, dans cet ordre

```bash
cargo check --workspace
cargo test -p colver-core 2>&1 | tail -40          # ~4 min ; baseline à jour : docs/journal-technique.md
cargo run -p colver-core --bin bench --release      # rollouts/s, 4 charges
```

Bindings Python (venv hors arbre suivi, Python ≥ 3.10) :

```bash
python3.13 -m venv .venv
.venv/bin/pip install -e .
.venv/bin/python -c "import colver; a=colver.Env.deal(dealer=1, seed=35); b=colver.Env.deal(dealer=1, seed=35); assert a.get_hands()==b.get_hands(); print('donne seedée reproductible', a.phase())"
```

Ne pas utiliser `cargo build -p colver-py` (échec d'édition de liens sur macOS) ; Maturin gère la liaison.

## Règles

- Aucun téléchargement de poids et aucun entraînement dans une baseline.
- Les chiffres de performance ne sont comparables qu'à machine, commit et options identiques ; ne
  jamais les comparer aux valeurs historiques de `docs/BENCH.md` sans le dire.
- Lister les tests ignorés avec leur raison (`grep -rn '#\[ignore' colver-core/src`) ; un test qui
  passe d'exécuté à ignoré est une régression à signaler.

## Comparaison upstream_legacy

Après tout changement de règle, la suite existante doit donner le **même nombre** de tests passés
(plus les nouveaux) et aucun attendu modifié. Le test `legacy_corpus`
(`cargo test -p colver-core --test legacy_corpus`) rejoue 1 312 donnes et solutions DD seedées et
compare chaque ligne à `colver-core/tests/fixtures/legacy_corpus.txt` : enchères, masques légaux
(empreinte), plis, belote, score de donne. Toute différence sous `upstream_legacy` est un bug tant
qu'elle n'est pas justifiée ; ne régénérer (`COLVER_REGEN_LEGACY_CORPUS=1`) qu'avec cette justification.

## Sortie

Mettre à jour la section baseline de `docs/audit-technique.md` (date, commit, commandes, résultats
bruts, limites) plutôt que créer un nouveau fichier.
