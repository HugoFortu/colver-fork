"""Une tranche d'entraînement nocturne (ML-01), bornée et surveillée.

    .venv-train/bin/python training/nightly/run_chunk.py --hours 3 --stop-at 06:00 -- <commande>

- **Bornes** : jamais plus de 3 h (`MAX_HOURS`, non négociable), et arrêt à l'heure
  `--stop-at` quoi qu'il arrive.
- **Avant de démarrer** : sur secteur, état thermique normal ou modéré, au moins 15 % de
  mémoire disponible, au moins 20 Go libres, pas de fichier `STOP`, pas d'autre tranche en
  cours.
- **Pendant** (chaque minute) : sur batterie, état critique, disque sous 20 Go ou fichier
  `STOP` → arrêt ; état sérieux ou mémoire sous 10 % → pause de 5 minutes (la charge est
  suspendue, puis reprend).
- **Arrêt propre** : SIGINT (la charge sauvegarde et sort), puis SIGTERM après 2 minutes,
  puis SIGKILL.
- **Pas de réseau** : la charge tourne dans un bac à sable macOS (`sandbox-exec`) qui refuse
  toute connexion, et sous `caffeinate`, qui empêche la veille pendant la tranche seulement.
- **Traces** : une ligne JSON par minute dans `<dossier>/logs/`, et un résumé dans
  `<dossier>/summaries/`. La dernière ligne JSON de la sortie de la charge, si elle en écrit
  une, est reprise dans le résumé.

La charge reçoit `COLVER_TRAIN_DIR`, `COLVER_TRAIN_DEADLINE` (heure d'arrêt, secondes Unix)
et `COLVER_TRAIN_THREADS` (6, la moitié des fils du Mac).
"""

import argparse
import datetime as dt
import json
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import guards  # noqa: E402

MAX_HOURS = 3.0
THREADS = 6
MIN_DISK_GB = 20.0
START_MIN_MEMORY_PCT = 15
PAUSE_MEMORY_PCT = 10
PAUSE_SECONDS = 300
GRACE_SECONDS = 120

# Tout est permis sauf le réseau (IP, entrant comme sortant).
SANDBOX = "(version 1)(allow default)(deny network-outbound (remote ip))(deny network-inbound (local ip))"


def stop_time(hours: float, stop_at: str, now: dt.datetime) -> dt.datetime:
    end = now + dt.timedelta(hours=min(hours, MAX_HOURS))
    hh, mm = map(int, stop_at.split(":"))
    clock = now.replace(hour=hh, minute=mm, second=0, microsecond=0)
    if clock <= now:
        clock += dt.timedelta(days=1)
    return min(end, clock)


def refuse_start(reading: guards.Reading, workdir: Path) -> str | None:
    if not reading.ac_power:
        return "sur batterie"
    if reading.thermal >= 2:
        return f"état thermique {guards.THERMAL[reading.thermal]}"
    if reading.memory_pct < START_MIN_MEMORY_PCT:
        return f"mémoire disponible {reading.memory_pct} %"
    if reading.disk_gb < MIN_DISK_GB:
        return f"{reading.disk_gb:.0f} Go libres"
    if (workdir / "STOP").exists():
        return "fichier STOP présent"
    return None


def signal_group(proc: subprocess.Popen, sig: int) -> None:
    try:
        os.killpg(proc.pid, sig)
    except ProcessLookupError:
        pass


def stop(proc: subprocess.Popen, poll: float) -> None:
    for sig, wait in [(signal.SIGINT, GRACE_SECONDS), (signal.SIGTERM, 30), (signal.SIGKILL, 10)]:
        signal_group(proc, signal.SIGCONT)
        signal_group(proc, sig)
        deadline = time.monotonic() + wait
        while time.monotonic() < deadline:
            if proc.poll() is not None:
                return
            time.sleep(min(1.0, poll))


def last_json_line(path: Path) -> dict | None:
    for line in reversed(path.read_text(errors="replace").splitlines()):
        line = line.strip()
        if line.startswith("{"):
            try:
                return json.loads(line)
            except json.JSONDecodeError:
                return None
    return None


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--hours", type=float, default=MAX_HOURS)
    parser.add_argument("--stop-at", default="06:00", help="heure d'arrêt absolue, HH:MM")
    parser.add_argument("--workdir", default=os.path.expanduser("~/colver-train"))
    parser.add_argument("--poll", type=float, default=60.0, help="secondes entre deux relevés")
    parser.add_argument("--label", default="tranche")
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command:
        parser.error("commande de la charge manquante (après --)")
    if args.hours <= 0 or args.hours > MAX_HOURS:
        parser.error(f"--hours doit être dans ]0 ; {MAX_HOURS}]")

    workdir = Path(args.workdir)
    for sub in ("logs", "summaries"):
        (workdir / sub).mkdir(parents=True, exist_ok=True)
    now = dt.datetime.now()
    stamp = now.strftime("%Y%m%d-%H%M%S")
    log_path = workdir / "logs" / f"{stamp}-{args.label}.jsonl"
    out_path = workdir / "logs" / f"{stamp}-{args.label}.out"
    summary_path = workdir / "summaries" / f"{stamp}-{args.label}.json"
    lock = workdir / "running.pid"

    summary = {"label": args.label, "start": now.isoformat(timespec="seconds"), "command": command,
               "hours_max": min(args.hours, MAX_HOURS), "threads": THREADS}

    def finish(reason: str, code: int | None, **extra) -> int:
        summary.update(end=dt.datetime.now().isoformat(timespec="seconds"), reason=reason,
                       returncode=code, **extra)
        summary_path.write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n")
        print(json.dumps(summary, ensure_ascii=False))
        return 0 if reason in ("fin de la charge", "heure d'arrêt atteinte") and code in (0, None, -2, 130) else 1

    if lock.exists():
        try:
            os.kill(int(lock.read_text().strip()), 0)
            return finish("refus : une tranche tourne déjà", None)
        except (ProcessLookupError, ValueError):
            lock.unlink()
    reading = guards.read(str(workdir))
    why = refuse_start(reading, workdir)
    if why:
        return finish(f"refus : {why}", None, first_reading=reading.as_dict())

    end = stop_time(args.hours, args.stop_at, now)
    summary["planned_end"] = end.isoformat(timespec="seconds")
    env = dict(os.environ, COLVER_TRAIN_DIR=str(workdir), COLVER_TRAIN_DEADLINE=str(int(end.timestamp())),
               COLVER_TRAIN_THREADS=str(THREADS), OMP_NUM_THREADS=str(THREADS), PYTHONUNBUFFERED="1")
    full = ["caffeinate", "-i", "-s", "sandbox-exec", "-p", SANDBOX, *command]
    lock.write_text(str(os.getpid()))
    pauses, max_thermal, readings = 0, reading.thermal, 0
    reason = "fin de la charge"
    try:
        with out_path.open("w") as out, log_path.open("w") as log:
            proc = subprocess.Popen(full, stdout=out, stderr=subprocess.STDOUT, env=env, start_new_session=True)
            paused_until = None
            while proc.poll() is None:
                time.sleep(args.poll if paused_until is None else min(args.poll, 5.0))
                if proc.poll() is not None:
                    break
                reading = guards.read(str(workdir))
                readings += 1
                max_thermal = max(max_thermal, reading.thermal)
                record = {"t": dt.datetime.now().isoformat(timespec="seconds"), **reading.as_dict(),
                          "paused": paused_until is not None}
                log.write(json.dumps(record, ensure_ascii=False) + "\n")
                log.flush()
                if dt.datetime.now() >= end:
                    reason = "heure d'arrêt atteinte"
                elif not reading.ac_power:
                    reason = "passage sur batterie"
                elif reading.thermal >= 3:
                    reason = "état thermique critique"
                elif reading.disk_gb < MIN_DISK_GB:
                    reason = "disque presque plein"
                elif (workdir / "STOP").exists():
                    reason = "fichier STOP"
                else:
                    hot = reading.thermal >= 2 or reading.memory_pct < PAUSE_MEMORY_PCT
                    if paused_until is None and hot:
                        pauses += 1
                        paused_until = time.monotonic() + PAUSE_SECONDS
                        signal_group(proc, signal.SIGSTOP)
                    elif paused_until is not None and time.monotonic() >= paused_until and not hot:
                        paused_until = None
                        signal_group(proc, signal.SIGCONT)
                    continue
                stop(proc, args.poll)
                break
            code = proc.wait()
    finally:
        lock.unlink(missing_ok=True)
    return finish(reason, code, pauses=pauses, max_thermal=guards.THERMAL[max_thermal], readings=readings,
                  log=str(log_path), output=str(out_path), workload_summary=last_json_line(out_path))


if __name__ == "__main__":
    sys.exit(main())
