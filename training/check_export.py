"""Vérifie qu'un réseau exporté par `export_raw` donne dans le moteur les mêmes valeurs Q
qu'en PyTorch (ML-01). Exige le binaire `dmc_forward` compilé en release.

    .venv-train/bin/python training/check_export.py
"""

import json
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
import torch

sys.path.insert(0, str(Path(__file__).parent))
from colver_train.model import PLAY_OBS_V2, DmcNet, export_raw, write_manifest  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
BINARY = ROOT / "target" / "release" / "dmc_forward"


def main() -> int:
    torch.manual_seed(2026)
    ok = True
    # (obs, cachée, manifeste) : l'ancien format deviné par la taille, puis play_v2 avec manifeste.
    for obs_dim, hidden, manifest in [(415, 1024, False), (415, 256, False), (PLAY_OBS_V2[1], 256, True)]:
        model = DmcNet(obs_dim, hidden).eval()
        # Des biais et des normes non triviaux, pour que l'ordre des paramètres compte.
        with torch.no_grad():
            for p in model.parameters():
                p.add_(torch.randn_like(p) * 0.05)
        obs = torch.rand(16, obs_dim)
        with torch.no_grad():
            expected = model(obs).numpy()
        with tempfile.TemporaryDirectory() as tmp:
            weights, obs_file = Path(tmp) / "w.bin", Path(tmp) / "obs.f32"
            export_raw(model, weights)
            if manifest:
                write_manifest(weights, hidden, ["house_coinche"], "check_export")
            obs_file.write_bytes(obs.numpy().astype("<f4").tobytes())
            shape = "manifest" if manifest else str(hidden)
            out = subprocess.run([str(BINARY), str(weights), shape, str(obs_file)],
                                 check=True, capture_output=True, text=True).stdout
        got = np.array([json.loads(line) for line in out.splitlines()])
        err = float(np.max(np.abs(got - expected)))
        scale = float(np.max(np.abs(expected)))
        passed = err <= 1e-4 * max(1.0, scale)
        ok &= passed
        print(f"obs {obs_dim}, cachée {hidden}{', manifeste' if manifest else ''} : écart max {err:.2e} (valeurs jusqu'à {scale:.2f}) "
              f"{'OK' if passed else 'ÉCHEC'}")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
