# Agents

**One object per seat that knows how to play a whole deal.** Everything that
decides *how* a seat plays lives in `colver-core/src/agent/`; the arena, the web
server and any script only build agents and ask them for actions.

## Why

Before this module, every caller re-implemented the same dispatch: "if this seat
uses IS-DD call `search`, else if it uses DMC write the observation, convert the
mask to canonical space, call `best_action`, convert back…". There were **ten
copies** — `arena.rs` (460 lines of it), `agent_tournament`, four tournament
binaries, `isdd_sweep`, `dmc_eval`, `joint_env`, and `game_manager.py`.

They drifted. The visible symptom: the web sampled IS-DD's determinized worlds
from the playgen GPU sidecar and pushed them into the search, while the arena
did not. The arena was benchmarking a **different, weaker agent** than the one
in production, under the same name.

The fix is ordinary object orientation. `Player` is a trait — Rust's equivalent
of an abstract base class — and each strategy is one implementation that owns
everything it needs: its models, its RNG, its per-deal state, and (for IS-DD)
its source of determinized worlds. World generation moved **inside** the agent,
so a caller cannot get it wrong by omission.

## Shape

```
AgentSpec  (what a bot TOML says)
   └─ build(seat) ──> Box<dyn Player>
                        └─ ComposedPlayer { bid: BidPolicy, play: CardPlayer }

trait Player      init_deal · observe · decide      (a seated bot, both phases)
trait BidPolicy   the auction half                  RuleBidPolicy · BidNetPolicy
trait CardPlayer  the play half                     IsDdPlayer · DmcPlayer ·
                                                    Oracle · Heuristic · Rule ·
                                                    Naive/SmartIsMcts

trait WorldSource   worlds(state, observer, n)      (crate::worlds)
   ├─ SidecarWorldSource   playgen on a remote GPU, batched   ← default
   ├─ LocalPlaygenSource   same model, in-process on CPU
   └─ UniformWorldSource   constraint-uniform
```

| file | what |
|------|------|
| `agent/mod.rs` | the traits, `MatchContext`, `Decision`, `Stats`, `AgentError` |
| `agent/spec.rs` | `AgentSpec` — TOML parsing and `build(seat)` |
| `agent/models.rs` | process-wide weight cache; **the only** place that reads a weight file's shape |
| `agent/isdd.rs` | `IsDdPlayer`, owns its `WorldSource` |
| `agent/dmc.rs` | `DmcPlayer` + the simple card players |
| `agent/bid.rs` | auction policies |
| `agent/ismcts.rs` | IS-MCTS baselines |
| `worlds.rs` | `WorldSource` and its three implementations |
| `game_loop.rs` | `play_deal` / `play_match` over `[Box<dyn Player>; 4]` |

## Lifecycle

```rust
let spec = AgentSpec::from_toml_file("arena/bots/web_dede.toml")?;
let mut players: [Box<dyn Player>; 4] =
    [spec.build(0)?, other.build(1)?, spec.build(2)?, other.build(3)?];
let mut ctx = MatchContext::new(dealer);

let result = game_loop::play_match(&mut players, dealer, &mut rng)?;
```

The one rule, and the one that every hand-written copy eventually got wrong:
**every player observes every action** — its own, its partner's, its opponents',
and the whole auction. That is what keeps belief states, world samplers and
credibility judges in sync with the game. A loop that skips one `observe` gives
you an agent that plays slightly worse for reasons nobody can find.

One exception, for now: announcement declarations (ANN-03, indices 32–36, first
trick under a profile with announcements). The loop declares for the player with
`announce::default_declaration` (its best announcement) and does not pass the
action to `observe`, because players do not read these indices yet. What is public
about a declaration (its nature, then the retained announcements) is in the state
that the players receive, through `masked_view`, and the cards of a revealed
announcement constrain every sampled world (`belote_facts`, ANN-05). Declaring is
not a player decision yet.

A second exception, for the classic belote take (CLA-03). During `Phase::Taking` (five
cards each and a public turned card), every bot decides with the same heuristic,
`bid::classic_take` (take at a strength threshold; no model was ever trained for it).
The loops do not pass taking actions to `observe`, and they call `init_deal` only once
the take is done and the hands are complete (`game_loop::init_players`,
`take_completed`): what the take made public (contract, taker, turned card) is in the
state. After the take, the turned card stays in the taker's hand in every masked view
and every sampled world (`classic::revealed_facts`) until it is played.

`init_deal` is also what resets per-deal state, so the same four players are
reused across a whole match rather than rebuilt (and their models reloaded) each
deal.

## Failure policy

Decisions return `Result`. A configured-but-unreachable dependency — in
practice, the playgen world sidecar — is an `AgentError`, **not** a silent
downgrade to weaker worlds. An agent that quietly changes strength turns every
measurement taken while it was degraded into a lie.

`[worlds] fallback` chooses:

- `strict` (default) — propagate the error. Correct for anything whose numbers
  will be compared.
- `uniform` — top up with constraint-uniform worlds and keep playing. The web
  uses this, because finishing the deal matters more there than matching the
  benchmark exactly.

Either way the substitution is **visible**: every decision reports where its
solved worlds came from.

```python
d = agent.decide(env)
d["worlds"]   # {'injected': 240, 'playgen': 0, 'belief': 0, 'uniform': 0}
```

`injected` = from the `WorldSource`; `belief`/`uniform` = the search's own
fallback sampling. A run that should be 100% playgen and isn't says so.

## Bot spec

The same TOML the arena reads, and what the PyO3 `Agent` takes:

```toml
profiles = "upstream_legacy"   # rules profiles this bot may sit at (default: upstream_legacy)

[bid]
strategy = "nn"        # heuristic|improved|improved_v2|improved_v3|smart|maxi|nn|playgen
model = "models/bid_v6_isdd_resume/bid_nn_final.bin"
hidden = 512
penalty = 0.0          # discount on high bids (counters DD-trained optimism)
temperature = 0.0      # >0 = softmax-sample instead of argmax
score_aware = true     # endgame adjustments, for nets that cannot see the score
canonical = false      # v7+: the net was trained on the canonical suit ordering

[play]
method = "isdd"        # isdd|dmc|dmc_then_isdd|ismcts|smart_ismcts|oracle|oracle_dd|heuristic|rule
model = "models/doudou50.bin"    # dmc / dmc_then_isdd
residual = true                  # DouDou50 / triforge architecture
time_ms = 1000         # per-move budget; 0 = count mode
determinizations = 240 # used when time_ms = 0
switch_at = 5          # dmc_then_isdd: trick at which IS-DD takes over
objective = "deal_score"  # IS-DD: deal_score (default) | card_points
cred_alpha = 0.0       # credibility world-weighting (see search/is_dd.rs)
parallel = true        # fan DD solves across the rayon pool

[worlds]
source = "playgen"     # sidecar|playgen|uniform      (default: sidecar)
model = "models/playgen/playgen_v2_final.bin"   # required by `playgen` (local, CPU)
url = "http://gpu-host:8003"   # `sidecar` only, or $COLVER_PLAYGEN_GPU_URL
temperature = 0.8
batch = 128            # worlds per refill under a time budget
fallback = "strict"    # strict|uniform

[belief]
model = "models/belief_v4_fix_v2.bin"
```

Only IS-DD methods consume `[worlds]`; the section is ignored elsewhere.

`profiles` (AGT-01) lists the rules profiles the bot may play. Absent, it is
`upstream_legacy` alone: every historical bot and model was built for those rules.
Outside `upstream_legacy`, `AgentSpec::check_profile` refuses any model and any world
source other than `uniform`, all of them trained under `upstream_legacy`; the parser
already rejects such a file. `arena/bots/house_coinche_p0.toml` (heuristic bidding,
IS-DD on uniform worlds) and `arena/bots/house_coinche_fallback.toml` (heuristic
bidding, `rule` play) are the two `house_coinche` bots; both also declare
`house_classic` (CLA-03) and `house_classic_announcements` (CLA-04). Note that `heuristic` play
reads all four hands (it was written for rollouts); at a table it only ever sees a
masked position, so `rule` is the hidden-information choice.

**Models with a manifest (ML-02).** The one exception to "no model outside
`upstream_legacy`": a `[play] model` for `dmc` / `dmc_then_isdd` whose weights come
with a manifest, `<weights>.manifest` (`colver_core::ml::manifest`, written by
`training/colver_train/model.py`). The manifest names the architecture (`dmc_mlp`),
the observation (`play_v2`, `ml/play_obs.rs`, 532 floats, every profile), the
actions (`play_cards_32`), the hidden size, the profiles the net was trained and
evaluated on, the weights' size and FNV-1a 64 hash. A spec may declare a profile
only if the manifest covers it (all-trump / no-trump contracts: only if it covers
`house_coinche`). At load, nothing is guessed from the file size: a weights file that
does not match its manifest is refused. Files without a manifest are the historical
formats, read as before and only under `upstream_legacy`. Other models (`[bid]`,
`[belief]`, playgen worlds) have no manifest format yet and stay refused outside
`upstream_legacy`.

**Générale (GEN-03).** Bots never announce a générale: every bidding strategy
decides in the 43-action v1 space (`Player::action` returns a v1 index), and the
générale only exists in the v2 schema (`bid_schema`). Humans can announce it through
the session, which bids in v2; bots then play the deal normally. IS-DD values a
générale world with its own objective (`generale::generale_root_scores`: does the
declarer take every trick alone?) instead of DD card points, which cannot tell a
partner's trick from the declarer's. A bot that announces the générale needs a bidder
that decides in v2 and an evaluation threshold (for instance the share of sampled
worlds where `generale::declarer_takes_all` holds); neither exists yet.

**All-trump and no-trump (TRU-04 to TRU-07).** Bids travel in the **v2 schema**
(`bid_schema`, 69 actions, the first 43 identical to v1): `BidFunction::bid` answers in v2,
players observe v2 indices, and `game_loop`, `arena::play_deal_hidden` and the session
apply them with `bid_schema::step_v2` (checked against `legal_bid_mask`). Under a profile
without TA/SA or générale, the v2 mask is the v1 mask and nothing changes.

The hand-written bidders (`heuristic`, `smart`, `improved*`, `maxi`, `bid_a_dd`) only know
colour trumps. `bid_eval::all_or_no_trump::with_all_or_no_trump` sits in front of them
(TRU-06):
- under a profile without TA/SA, it returns the colour bidder's answer unchanged;
- when the highest bid is TA/SA, the colour bidder is not consulted
  (`answer_all_or_no_trump`): support the partner with a jack (TA) or an ace (SA), coinche
  an opponent with two of them, otherwise overbid in a better mode, otherwise pass;
- otherwise it bids TA or SA when `evaluate_all_trump` / `evaluate_no_trump` is worth at
  least the colour bid.

The TA/SA thresholds come from `bin/all_no_calibrate.rs`: each threshold makes contracts
at least as often as the colour threshold for the same amount, measured double-dummy.
No bot announces the générale. Specs with a model or playgen worlds are not consulted by
the session in a match whose bids go beyond v1.

Card play of a TA/SA contract goes to the primary player. The DD solver and IS-DD are
exact there (TRU-05, checked against brute force). The heuristic players
(`rule_player::rule_play_action`, `rollout::heuristic_play_action`,
`maxi::maxi_play_action`) share one hidden-information TA/SA policy,
`rule_player::all_or_no_trump_play_action`: cash a master card, otherwise lead the
weakest card of the longest suit; give points to a partner who is sure to win;
otherwise take with the weakest sure winner, or duck cheaply. The beliefs
(`CardBeliefs`, `BeliefState`) take their hard facts from `play::play_deduction`,
which in TA adds `lead_ceiling`: following under the best card of the led suit
proves there is no stronger card in that suit, since the player had to overtake.
Soft inferences, which were written for a colour trump, are skipped in TA/SA, and so
is reading a coinche over a TA/SA bid as a suit. `game_replay::TrumpCeilingTracker`
(playgen training only, refused under house rules) does not track the TA ceiling.

## Paired arena

`arena paired <a> <b> --profile P --deals N` ([arena.rs](../colver-core/src/arena.rs))
plays the **same deals** twice, each bot taking N-S once, under a rules profile
(`Ruleset::for_evaluation`: house profiles are accepted there, never in a session; they
are played without announcements or all-trump/no-trump, which the engine does not play
yet, and without générale, which bots never announce: see below). Every player receives `agent::masked_view` only, at decisions and
observations alike; every action is checked against the engine's legal mask, and an
illegal action, an error or a panic is counted as a fault and replaced by the first legal
action. Deals and player seeds depend on the seed and the deal index only, so a run
replays identically on any number of threads. The report gives the per-deal advantage
with a 95 % interval, paired wins, contract success, faults and decision latency
(p50/p95/p99, measured while all threads are busy). Rows are appended to
`arena/results/paired.csv` (not versioned); runs worth keeping go to
`docs/measurements/index.jsonl`.

⚠️ **The default is `sidecar`, and the sidecar server is not published.** colver.net
serves the same playgen model behind a batching HTTP service on a GPU, roughly 50×
faster than the CPU path — that is deployment infrastructure, not engine, and it stays
private. Nothing about the *model* is withheld: same weights (on the Hub), same sampler
(`playgen/infer.rs`, pure Rust, no CUDA), same worlds in distribution. Only the
throughput differs. So a bot you run yourself wants `source = "playgen"`, and
`arena/bots/web_dede_cpu.toml` is that bot, ready to run.

The `sidecar` source itself is still here — it is a plain HTTP client — so pointing it at
a server of your own works.

`strategy = "playgen"` is the odd one out: `model` points at a **playgen v2**
checkpoint, not a bid net, and the policy (`PlaygenBidPolicy`, in
[agent/bid.rs](../colver-core/src/agent/bid.rs)) needs the whole visible prefix, so
it tracks the deal through `init_deal` / `observe` like a `WorldSource` does — which
is why `build_bid` takes the seat. `temperature` works as for `nn`. It falls back to
`ImprovedV2` when the sampler cannot answer: over-long auction, a non-v2 model, or a
sampled action that turns out illegal. The strategies themselves live in
`colver-core/src/bid/bid_eval/`, one file each.

## Python

```python
import colver
agent = colver.Agent(spec_toml, seat=1)        # or Agent.from_file(path, seat)
agent.init_deal(env)

while not env.is_terminal():
    action = agent.decide(env)["action"] if env.current_player() == agent.seat else human()
    for a in all_agents:
        a.observe(env, action)                 # env still *before* the move
    env.step(action)
```

Two read-only companions, deliberately **not** part of `Agent` — looking at what
a model believes must never be able to change how a bot plays:

- `colver.Analyst` — playgen introspection: `marginals`, `bid_policy`,
  `auction_deals`.
- `colver.Beliefs` — the card-belief models (NN + heuristic) from one seat.

Both offer `replay(...)`, which rebuilds their state at any position from the
deal and the action list, so the analysis pages can jump around without keeping
a live object per view.

The web's translation from its agent-type names (`dede`, `doudou`, `oracle_dd`)
to specs lives in `python/colver/web/agents.py`.

## See also

- [ARCHITECTURE.md](ARCHITECTURE.md) — the rest of the crate
- `colver-core/src/search/is_dd.rs` — the IS-DD search itself, heavily commented
- `colver-core/src/playgen/` — the world model; `infer.rs` runs it on the CPU in pure Rust
