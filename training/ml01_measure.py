"""Mesure de débit de ML-01, à lancer sous le harnais (moins de 10 minutes) :

    .venv-train/bin/python training/nightly/run_chunk.py --hours 0.25 --poll 30 --label ml01 -- \
        .venv-train/bin/python training/ml01_measure.py

1. acteurs seuls : `dmc_throughput` (moteur + réseau DMC sur CPU), 6 fils, cachée 1024 et 512 ;
2. apprenant seul : `bench_learner.py`, GPU Apple et CPU, cachée 1024 et 512, lots de 1024 et
   4096 ;
3. les deux ensemble, comme en entraînement : acteurs sur 5 fils pendant que l'apprenant
   tourne sur le GPU (cachée 1024, lots de 4096).

Chaque résultat est une ligne JSON ; la dernière résume.
"""

import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ACTORS = ROOT / "target" / "release" / "dmc_throughput"
LEARNER = [sys.executable, str(ROOT / "training" / "bench_learner.py")]
THREADS = int(os.environ.get("COLVER_TRAIN_THREADS", "6"))


def run(cmd: list[str]) -> list[dict]:
    out = subprocess.run(cmd, check=True, capture_output=True, text=True).stdout
    rows = [json.loads(line) for line in out.splitlines() if line.startswith("{")]
    for row in rows:
        print(json.dumps(row), flush=True)
    return rows


def main() -> None:
    actors = {}
    for hidden, seconds in [(1024, 60), (512, 30)]:
        (row,) = run([str(ACTORS), "--threads", str(THREADS), "--seconds", str(seconds), "--hidden", str(hidden)])
        actors[hidden] = row["decisions_per_sec"]

    learner = run(LEARNER + ["--threads", str(THREADS), "--seconds", "15"])

    # Ensemble : un fil de moins pour les acteurs, l'apprenant garde le sien.
    together = subprocess.Popen([str(ACTORS), "--threads", str(THREADS - 1), "--seconds", "60", "--hidden", "1024"],
                                stdout=subprocess.PIPE, text=True)
    learner_together = run(LEARNER + ["--threads", "1", "--seconds", "45", "--devices", "mps",
                                      "--hidden", "1024", "--batch", "4096"])
    actors_together = json.loads(together.communicate()[0].strip().splitlines()[-1])
    print(json.dumps({**actors_together, "bench": "dmc_actors_with_learner"}), flush=True)

    best = max((r for r in learner if "samples_per_sec" in r and r["hidden"] == 1024), key=lambda r: r["samples_per_sec"])
    print(json.dumps({
        "summary": "ml01",
        "actors_decisions_per_sec": {"1024": actors[1024], "512": actors[512]},
        "learner_best_1024": {k: best[k] for k in ("device", "batch", "samples_per_sec")},
        "together": {"actors_decisions_per_sec": actors_together["decisions_per_sec"],
                     "learner_samples_per_sec": learner_together[0]["samples_per_sec"]},
    }), flush=True)


if __name__ == "__main__":
    main()
