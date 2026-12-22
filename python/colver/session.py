"""Contrat de session de colver-fork (ticket SES-06).

Adaptateur mince au-dessus de la crate Rust ``colver-session`` : aucune règle
n'est écrite en Python. Les objets suivent le schéma JSON v1
(``colver-session/schema/v1/``) : cartes ``"JH"``, sièges ``"south"``, équipes
``"ns"``, actions ``{"type": "play_card", "card": "JH"}``.

Exemple ::

    from colver.session import Bot, Match

    match, transition = Match.create("upstream_legacy", seed=42)
    bot = Bot("east")
    seat = match.current_player
    if seat == "east":
        decision = bot.decide(match)  # le GIL est libéré pendant le calcul
        match.apply_action(seat, decision["action"], match.revision)

Le ``Match`` et ses snapshots contiennent la graine et les mains : ils restent
côté serveur. Un client ne reçoit que ``match.observe(seat)`` et
``transition.events_for(seat)``.
"""

from colver._colver import (
    SESSION_ERROR_CODES as ERROR_CODES,
    SESSION_SCHEMA_VERSION as SCHEMA_VERSION,
    SESSION_SNAPSHOT_VERSION as SNAPSHOT_VERSION,
    UPSTREAM_LEGACY,
    Bot,
    Match,
    SessionError,
    Transition,
)

SEATS = ("north", "east", "south", "west")

__all__ = [
    "Bot",
    "ERROR_CODES",
    "Match",
    "SCHEMA_VERSION",
    "SEATS",
    "SNAPSHOT_VERSION",
    "SessionError",
    "Transition",
    "UPSTREAM_LEGACY",
]
