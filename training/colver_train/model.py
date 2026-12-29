"""Réseau DMC, identique à l'inférence du moteur (`colver-core/src/dmc/dmc_net.rs`, variante
standard) : obs → H (LayerNorm + ReLU) ×3 → 32 valeurs Q, une par carte.

L'export écrit les poids en f32 petit-boutiste dans l'ordre que lit `DmcNet::from_floats` :
pour chaque couche cachée W (sortie × entrée, l'ordre de PyTorch), b, gamma, beta ; puis W et b
de la sortie.
"""

import subprocess
from pathlib import Path

import numpy as np
import torch
from torch import nn

NUM_ACTIONS = 32
LN_EPS = 1e-5


class DmcNet(nn.Module):
    def __init__(self, obs_dim: int, hidden: int = 1024):
        super().__init__()
        self.obs_dim, self.hidden = obs_dim, hidden
        dims = [obs_dim, hidden, hidden]
        self.linears = nn.ModuleList(nn.Linear(d, hidden) for d in dims)
        self.norms = nn.ModuleList(nn.LayerNorm(hidden, eps=LN_EPS) for _ in dims)
        self.out = nn.Linear(hidden, NUM_ACTIONS)

    def forward(self, obs: torch.Tensor) -> torch.Tensor:
        x = obs
        for linear, norm in zip(self.linears, self.norms):
            x = torch.relu(norm(linear(x)))
        return self.out(x)


def export_raw(model: DmcNet, path: Path) -> int:
    """Écrit les poids au format du moteur ; renvoie le nombre de f32 écrits."""
    parts = []
    for linear, norm in zip(model.linears, model.norms):
        parts += [linear.weight, linear.bias, norm.weight, norm.bias]
    parts += [model.out.weight, model.out.bias]
    flat = np.concatenate([p.detach().float().cpu().numpy().ravel() for p in parts]).astype("<f4")
    path.write_bytes(flat.tobytes())
    return flat.size


# ---- Manifeste (ML-02), le format de colver-core/src/ml/manifest.rs ----

PLAY_OBS_V2 = ("play_v2", 532)
PLAY_CARDS = ("play_cards_32", 32)


def fnv1a64(data: bytes) -> int:
    """FNV-1a 64 bits, la même que le moteur."""
    h = 0xCBF29CE484222325
    for b in data:
        h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def engine_commit(root: Path) -> str:
    try:
        sha = subprocess.run(["git", "-C", str(root), "rev-parse", "HEAD"], capture_output=True,
                             text=True, check=True).stdout.strip()
        dirty = subprocess.run(["git", "-C", str(root), "status", "--porcelain", "--untracked-files=no"],
                               capture_output=True, text=True, check=True).stdout.strip()
        return sha + ("-dirty" if dirty else "")
    except (OSError, subprocess.CalledProcessError):
        return "unknown"


def write_manifest(weights: Path, hidden: int, profiles: list[str], commit: str, license: str = "MIT",
                   extra: dict[str, str] | None = None, obs=PLAY_OBS_V2, actions=PLAY_CARDS) -> Path:
    """Écrit `<poids>.manifest` pour un réseau DMC exporté par `export_raw`."""
    data = weights.read_bytes()
    lines = [
        "colver-weights-manifest", "schema=1", "model=dmc_play", "architecture=dmc_mlp", f"hidden={hidden}",
        f"obs_schema={obs[0]}", f"obs_dim={obs[1]}", f"action_schema={actions[0]}", f"profiles={','.join(profiles)}",
        f"weights_bytes={len(data)}", f"weights_fnv1a64={fnv1a64(data):016x}", f"engine_commit={commit}",
        f"license={license}",
    ]
    for key, value in (extra or {}).items():
        if not key.startswith(("metric.", "note.")):
            raise ValueError(f"clé libre « {key} » : metric.* ou note.* seulement")
        lines.append(f"{key}={value}")
    path = weights.with_name(weights.name + ".manifest")
    path.write_text("\n".join(lines) + "\n")
    return path
