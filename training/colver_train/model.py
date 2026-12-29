"""Réseau DMC, identique à l'inférence du moteur (`colver-core/src/dmc/dmc_net.rs`, variante
standard) : obs → H (LayerNorm + ReLU) ×3 → 32 valeurs Q, une par carte.

L'export écrit les poids en f32 petit-boutiste dans l'ordre que lit `DmcNet::from_floats` :
pour chaque couche cachée W (sortie × entrée, l'ordre de PyTorch), b, gamma, beta ; puis W et b
de la sortie.
"""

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
