"""Garde-fous de l'entraînement nocturne (ML-01), sans `sudo` ni dépendance :

- alimentation : `pmset -g batt` (secteur ou batterie) ;
- état thermique : `NSProcessInfo.thermalState`, que macOS publie pour toutes les apps
  (0 normal, 1 modéré, 2 sérieux, 3 critique), lu par le runtime Objective-C via ctypes ;
- mémoire : `sysctl kern.memorystatus_level`, pourcentage de mémoire disponible ;
- disque : espace libre du dossier de travail.
"""

import ctypes
import ctypes.util
import shutil
import subprocess
from dataclasses import asdict, dataclass

THERMAL = ["normal", "modéré", "sérieux", "critique"]

_objc = ctypes.cdll.LoadLibrary(ctypes.util.find_library("objc"))
ctypes.cdll.LoadLibrary("/System/Library/Frameworks/Foundation.framework/Foundation")
_objc.objc_getClass.restype = ctypes.c_void_p
_objc.objc_getClass.argtypes = [ctypes.c_char_p]
_objc.sel_registerName.restype = ctypes.c_void_p
_objc.sel_registerName.argtypes = [ctypes.c_char_p]
_send_ptr = ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p)(("objc_msgSend", _objc))
_send_long = ctypes.CFUNCTYPE(ctypes.c_long, ctypes.c_void_p, ctypes.c_void_p)(("objc_msgSend", _objc))


def thermal_state() -> int:
    info = _send_ptr(_objc.objc_getClass(b"NSProcessInfo"), _objc.sel_registerName(b"processInfo"))
    return int(_send_long(info, _objc.sel_registerName(b"thermalState")))


def on_ac_power() -> bool:
    out = subprocess.run(["pmset", "-g", "batt"], capture_output=True, text=True, check=True).stdout
    return "'AC Power'" in out.splitlines()[0]


def memory_available_pct() -> int:
    out = subprocess.run(["sysctl", "-n", "kern.memorystatus_level"], capture_output=True, text=True, check=True)
    return int(out.stdout.strip())


def disk_free_gb(path: str) -> float:
    return shutil.disk_usage(path).free / 1e9


@dataclass
class Reading:
    ac_power: bool
    thermal: int
    memory_pct: int
    disk_gb: float

    def as_dict(self) -> dict:
        d = asdict(self)
        d["thermal_label"] = THERMAL[self.thermal] if 0 <= self.thermal < 4 else str(self.thermal)
        d["disk_gb"] = round(self.disk_gb, 1)
        return d


def read(path: str) -> Reading:
    return Reading(on_ac_power(), thermal_state(), memory_available_pct(), disk_free_gb(path))


if __name__ == "__main__":
    import json
    import os
    print(json.dumps(read(os.path.expanduser("~")).as_dict(), ensure_ascii=False))
