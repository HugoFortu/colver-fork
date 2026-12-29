"""Débit de l'apprenant DMC (ML-01) : pas d'optimisation par seconde du réseau du moteur,
perte de Monte-Carlo (Q de l'action jouée contre le retour de la donne), sur le GPU Apple
(MPS) et sur CPU. Données aléatoires : seul le coût compte.

    .venv-train/bin/python training/bench_learner.py --threads 6 --seconds 15

Sortie : une ligne JSON par configuration.
"""

import argparse
import json
import sys
import time
from pathlib import Path

import torch

sys.path.insert(0, str(Path(__file__).parent))
from colver_train.model import DmcNet, NUM_ACTIONS  # noqa: E402


def sync(device: str) -> None:
    if device == "mps":
        torch.mps.synchronize()


def bench(device: str, hidden: int, batch: int, seconds: float, obs_dim: int) -> dict:
    model = DmcNet(obs_dim, hidden).to(device)
    opt = torch.optim.Adam(model.parameters(), lr=1e-4)
    obs = torch.rand(batch, obs_dim, device=device)
    action = torch.randint(0, NUM_ACTIONS, (batch, 1), device=device)
    ret = torch.rand(batch, device=device)

    def step() -> None:
        q = model(obs).gather(1, action).squeeze(1)
        loss = torch.mean((q - ret) ** 2)
        opt.zero_grad(set_to_none=True)
        loss.backward()
        opt.step()

    for _ in range(3):
        step()
    sync(device)
    steps, start = 0, time.perf_counter()
    while time.perf_counter() - start < seconds:
        for _ in range(5):
            step()
        sync(device)
        steps += 5
    elapsed = time.perf_counter() - start
    return {"bench": "dmc_learner", "device": device, "hidden": hidden, "batch": batch,
            "obs_dim": obs_dim, "threads": torch.get_num_threads(), "seconds": round(elapsed, 1),
            "steps_per_sec": round(steps / elapsed, 2), "samples_per_sec": round(steps * batch / elapsed)}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--threads", type=int, default=6)
    parser.add_argument("--seconds", type=float, default=15)
    parser.add_argument("--obs-dim", type=int, default=415)
    parser.add_argument("--devices", default="mps,cpu")
    parser.add_argument("--hidden", default="1024,512")
    parser.add_argument("--batch", default="1024,4096")
    args = parser.parse_args()
    torch.set_num_threads(args.threads)
    torch.manual_seed(2026)
    for device in args.devices.split(","):
        if device == "mps" and not torch.backends.mps.is_available():
            print(json.dumps({"bench": "dmc_learner", "device": "mps", "error": "MPS indisponible"}))
            continue
        for hidden in map(int, args.hidden.split(",")):
            for batch in map(int, args.batch.split(",")):
                print(json.dumps(bench(device, hidden, batch, args.seconds, args.obs_dim)), flush=True)


if __name__ == "__main__":
    main()
