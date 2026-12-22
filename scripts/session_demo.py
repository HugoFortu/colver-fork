"""Partie complète à travers le contrat de session (SES-06).

Un siège « humain » joue au hasard parmi ses actions légales (celles de sa vue
filtrée) ; les trois autres sont des bots. Le script ne connaît aucune règle :
tout passe par `colver.session`.

    python scripts/session_demo.py [graine] [--spec arena/bots/xxx.toml]
"""

from __future__ import annotations

import argparse
import random
from pathlib import Path

from colver.session import UPSTREAM_LEGACY, Bot, Match


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("seed", nargs="?", type=int, default=42)
    parser.add_argument("--spec", type=Path, help="spec TOML des bots (défaut : heuristique)")
    parser.add_argument("--deadline-ms", type=int, default=2000)
    args = parser.parse_args()

    spec = args.spec.read_text() if args.spec else None
    bots = {seat: Bot(seat, spec, args.deadline_ms) for seat in ("east", "south", "west")}
    for bot in bots.values():
        if spec and bot.degraded:
            print(f"{bot.seat} : secours heuristique ({bot.degraded})")

    human = random.Random(args.seed)
    match, transition = Match.create(UPSTREAM_LEGACY, args.seed)
    sources: dict[str, int] = {}
    while match.winner is None:
        if match.phase == "deal_over":
            result = match.deal_results[-1]
            print(f"donne {result['number']:>2} : {result['scores']}  total {match.scores}")
            transition = match.start_next_deal(match.revision)
            continue
        seat = match.current_player
        if seat in bots:
            decision = bots[seat].decide(match)
            sources[decision["source"]] = sources.get(decision["source"], 0) + 1
            action = decision["action"]
        else:
            action = human.choice(match.observe(seat)["legal_actions"])
        transition = match.apply_action(seat, action, match.revision)

    for event in transition.public_events():
        if event["type"] == "match_ended":
            print(f"fin du match : {event}")
    print(f"gagnant {match.winner}, {match.deal_number} donnes, décisions des bots {sources}")


if __name__ == "__main__":
    main()
