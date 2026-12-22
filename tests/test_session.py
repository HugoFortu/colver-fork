"""Bout en bout de la liaison Python du contrat de session (SES-06).

Les règles sont testées côté Rust (`cargo test -p colver-session`) ; ici, on
vérifie que l'adaptateur les expose fidèlement : partie complète, refus avec
code stable et état inchangé, vues et événements filtrés, snapshot et rejeu,
bots et leurs secours, GIL libéré pendant les décisions, stubs à jour.
"""

from __future__ import annotations

import ast
import json
import random
import threading
import time
from pathlib import Path

import pytest

from colver.session import (
    ERROR_CODES,
    SCHEMA_VERSION,
    SEATS,
    UPSTREAM_LEGACY,
    Bot,
    Match,
    SessionError,
    Transition,
)

ROOT = Path(__file__).resolve().parent.parent
ISDD = (
    '[bid]\nstrategy = "improved_v2"\n[play]\nmethod = "isdd"\n'
    'determinizations = {n}\nparallel = false\n[worlds]\nsource = "uniform"\n'
)


def step(m: Match, rng: random.Random, bots: dict[str, Bot] | None = None) -> Transition:
    """Fait avancer le match d'une opération : bot si le siège en a un, sinon coup au hasard."""
    if m.phase == "deal_over":
        return m.start_next_deal(m.revision)
    seat = m.current_player
    if bots and seat in bots:
        action = bots[seat].decide(m)["action"]
    else:
        action = rng.choice(m.observe(seat)["legal_actions"])
    return m.apply_action(seat, action, m.revision)


def refused(fn, code: str) -> SessionError:
    with pytest.raises(SessionError) as info:
        fn()
    assert info.value.code == code, info.value
    return info.value


def test_constants_follow_the_schema():
    assert SCHEMA_VERSION == 1
    errors = json.loads((ROOT / "colver-session/schema/v1/errors.json").read_text())
    assert sorted(ERROR_CODES) == sorted(e["code"] for e in errors["examples"])
    refused(lambda: Match.create("house_coinche", 1), "UNSUPPORTED_RULESET")


def test_one_human_and_three_bots_play_a_full_match():
    rng = random.Random(1)
    m, first = Match.create(UPSTREAM_LEGACY, 2026)
    assert first.revision == 0 and m.phase == "bidding"
    bots = {s: Bot(s) for s in ("east", "south", "west")}
    deals = 1
    while m.winner is None:
        before = m.revision
        t = step(m, rng, bots)
        assert t.revision == m.revision > before
        deals += any(e["event"]["type"] == "deal_started" for e in t.events)
    assert m.phase == "match_over"
    assert max(m.scores.values()) >= 2000
    assert len(m.deal_results) == deals == m.deal_number
    assert m.observe("north")["winner"] == m.winner
    refused(lambda: m.start_next_deal(m.revision), "MATCH_OVER")
    refused(lambda: bots["east"].decide(m), "MATCH_OVER")


def test_rejections_carry_a_code_and_change_nothing():
    m, _ = Match.create(UPSTREAM_LEGACY, 5)
    seat = m.current_player
    other = SEATS[(SEATS.index(seat) + 1) % 4]
    before = m.snapshot()
    errors = json.loads((ROOT / "colver-session/schema/v1/errors.json").read_text())
    messages = {e["code"]: e["message"] for e in errors["examples"]}
    cases = [
        (lambda: m.apply_action(other, {"type": "pass"}, m.revision), "NOT_YOUR_TURN"),
        (lambda: m.apply_action(seat, {"type": "pass"}, m.revision + 1), "STALE_REVISION"),
        (lambda: m.apply_action(seat, {"type": "coinche"}, m.revision), "INVALID_ACTION"),
        (lambda: m.apply_action(seat, {"type": "play_card", "card": "JH"}, m.revision), "WRONG_PHASE"),
        (lambda: m.apply_action(seat, {"type": "teleport"}, m.revision), "INVALID_ACTION"),
        (lambda: m.apply_action(seat, {"type": "play_card", "card": "ZZ"}, m.revision), "INVALID_ACTION"),
        (lambda: m.apply({"op": "nope"}, m.revision), "INVALID_ACTION"),
        (lambda: m.start_next_deal(m.revision), "WRONG_PHASE"),
    ]
    for fn, code in cases:
        error = refused(fn, code)
        assert str(error) == f"{code}: {error.message}"
        assert error.message == messages[code]
        assert m.snapshot() == before
    with pytest.raises(ValueError):
        m.observe("nord")


def test_views_and_events_hide_other_hands():
    rng = random.Random(3)
    m, first = Match.create(UPSTREAM_LEGACY, 11)
    hands = {s: m.hand(s) for s in SEATS}
    for seat in SEATS:
        view = m.observe(seat)
        assert view["own_hand"] == hands[seat]
        text = json.dumps(view)
        for other in SEATS:
            if other != seat:
                assert all(json.dumps(c) not in text for c in hands[other])
        dealt = [e for e in first.events_for(seat) if e["type"] == "hand_dealt"]
        assert dealt == [{"type": "hand_dealt", "seat": seat, "cards": hands[seat]}]
    assert all(e["type"] != "hand_dealt" for e in first.public_events())
    assert first.to_dict() == {"revision": first.revision, "events": first.events}
    t = step(m, rng)
    assert [e["type"] for e in t.public_events()] == ["player_acted"]


def test_snapshot_survives_json_and_replay_rebuilds_the_match():
    rng = random.Random(4)
    m, _ = Match.create(UPSTREAM_LEGACY, 99)
    journal = []
    for _ in range(150):
        if m.winner is not None:
            break
        if m.phase == "deal_over":
            op = {"op": "start_next_deal"}
        else:
            seat = m.current_player
            op = {"op": "action", "seat": seat, "action": rng.choice(m.legal_actions(seat))}
        m.apply(op, m.revision)
        journal.append(op)

        stored = json.loads(json.dumps(m.snapshot()))
        restored = Match.restore(stored)
        assert restored.snapshot() == m.snapshot()
        assert all(restored.observe(s) == m.observe(s) for s in SEATS)

    assert Match.replay(UPSTREAM_LEGACY, 99, journal).snapshot() == m.snapshot()
    broken = m.snapshot()
    broken["hands"]["north"] = broken["hands"]["east"]
    refused(lambda: Match.restore(broken), "INVALID_SNAPSHOT")
    refused(lambda: Match.restore({"snapshot_version": 1}), "INVALID_SNAPSHOT")


def test_bots_fall_back_and_say_why():
    m, _ = Match.create(UPSTREAM_LEGACY, 8)
    seat = m.current_player
    waiting = SEATS[(SEATS.index(seat) + 1) % 4]
    refused(lambda: Bot(waiting).decide(m), "NOT_YOUR_TURN")

    sidecar = Bot(seat, '[bid]\nstrategy = "rollout"\n[worlds]\nsource = "sidecar"\n')
    assert sidecar.degraded and "sidecar" in sidecar.degraded
    broken = Bot(seat, "this is not toml [")
    assert broken.degraded
    for bot in (sidecar, broken):
        d = bot.decide(m)
        assert d["source"] == "fallback" and d["reason"] == "no_primary"
        assert d["action"] in m.legal_actions(seat)

    healthy = Bot(seat, ISDD.format(n=4), deadline_ms=60_000)
    assert healthy.degraded is None and healthy.seat == seat
    d = healthy.decide(m)
    assert d["source"] == "primary" and d["reason"] is None and d["elapsed_ms"] >= 0

    # Jusqu'au jeu de la carte, pour qu'une recherche lente ait quelque chose à chercher.
    rng = random.Random(8)
    while not (m.phase == "play" and len(m.legal_actions(m.current_player)) > 1):
        step(m, rng)
    slow = Bot(m.current_player, ISDD.format(n=100_000), deadline_ms=20)
    started = time.perf_counter()
    d = slow.decide(m)
    assert time.perf_counter() - started < 2.0
    assert d["source"] == "fallback" and d["reason"] == "timeout"
    assert d["action"] in m.legal_actions(m.current_player)
    assert slow.degraded


def position_to_think(seed: int) -> Match:
    """Début de jeu de la carte, avec au moins trois cartes jouables."""
    rng = random.Random(seed)
    m, _ = Match.create(UPSTREAM_LEGACY, seed)
    while not (
        m.phase == "play"
        and len(m.hand(m.current_player)) >= 7
        and len(m.legal_actions(m.current_player)) >= 3
    ):
        step(m, rng)
    return m


def test_bot_decisions_release_the_gil():
    base = position_to_think(1)

    def think(m: Match) -> None:
        d = Bot(m.current_player, ISDD.format(n=20), deadline_ms=60_000).decide(m)
        assert d["source"] == "primary", d

    serial, parallel = [], []
    for _ in range(3):
        tables = [Match.restore(base.snapshot()) for _ in range(2)]
        started = time.perf_counter()
        for m in tables:
            think(m)
        serial.append(time.perf_counter() - started)

        tables = [Match.restore(base.snapshot()) for _ in range(2)]
        threads = [threading.Thread(target=think, args=(m,)) for m in tables]
        started = time.perf_counter()
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        parallel.append(time.perf_counter() - started)
    # Deux décisions identiques : ~0,5 si le GIL est libéré, ~1 sinon.
    assert min(parallel) < 0.8 * min(serial), (serial, parallel)


def test_stubs_list_the_session_api():
    tree = ast.parse((ROOT / "python/colver/_colver.pyi").read_text())
    stubbed = {
        node.name: {n.name for n in node.body if isinstance(n, ast.FunctionDef)}
        | {n.target.id for n in node.body if isinstance(n, ast.AnnAssign)}
        for node in tree.body
        if isinstance(node, ast.ClassDef)
    }
    for cls in (Match, Bot, Transition):
        public = {name for name in dir(cls) if not name.startswith("_")}
        assert public == stubbed[cls.__name__] - {"__init__"}, cls.__name__
    assert {"code", "message"} <= stubbed["SessionError"]
