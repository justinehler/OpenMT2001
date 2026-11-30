//! `--actions FILE`: timed actions for the local human.
//! Local cities support business and property actions, or standalone auction-leave scripts.
//!
//! One action per line, `TICK ACTION ARGS...`, where TICK is the Total tick
//! (clock timing word 0) at or after which the action runs. Blank lines and
//! text after `#` are ignored. Actions run in tick order, then file order.
//!
//! ```text
//! 200   buy 12              # property offer on unowned block 12 (auction request)
//! 200   buy 12 2500         #   with the offer amount stepped to 2500
//! 900   build 12 0          # build business type 0 on block 12, first free lot
//! 900   build 12 0 2x2 h1 q0  #   2x2 footprint, height 1, quality tab 0
//! 1400  price 12 0 +3       # three price arrow clicks on product 0, then Apply
//! 1400  stock 12 0 -2       # two stock arrow clicks on product 0, then Apply
//! 1800  auction-leave       # press the enabled no-bid button once
//! 1400  rent 12 +1          # apartment rent arrow, then Apply
//! 1900  property-sell 12    # sell property through its Lease/Sell panel
//! 2000  sell 12             # sell the first business this player owns on 12
//! 2000  convert 12 3        # convert it to business type 3
//! 2400  demolish 12         # demolish it
//! 2600  card                # open the held event card and press its first button
//! 2600  card 3              #   or press button 3 (discard)
//! 3000  offer 20 4000       # property offer on block 20, owned by another player
//! 3000  chat hello there    # chat line to every other player
//! ```
//!
//! Each action goes through the entry point the windowed interface uses for
//! the same clicks (`connected_actions.rs`), so in a connected game it
//! travels to the authority and back exactly like a click. An action the game
//! refuses prints a refusal line; it is not a failure.
//!
//! The hourly comparison captures each peer at the hour tick (a multiple of
//! 625). A click writes the clicking peer's own state at once: a planner drag
//! draws its placement stream (tag 16), and Sell/Demolish/Convert set the
//! building's pending bytes until the command commits. Keep paired peers'
//! drags within the same hour and keep those clicks off the hour tick, as
//! tools/mp-soak-actions/ does.
use std::collections::BTreeMap;

/// City blocks (category records) on the board.
const CATEGORIES: u32 = 52;
/// Business catalog rows.
const BUSINESSES: u32 = 45;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Property offer on a block nobody owns: the city auction request.
    Buy {
        category: u32,
        amount: Option<u32>,
    },
    /// Property offer on a block another player owns; that player's
    /// `--dialogs` policy accepts or rejects it.
    Offer {
        category: u32,
        amount: Option<u32>,
    },
    /// Sell a property through its Lease/Sell panel.
    PropertySell {
        category: u32,
    },
    Build {
        category: u32,
        business: u32,
        size: Option<[i32; 2]>,
        height: Option<i32>,
        quality: u8,
    },
    /// Retail price arrow clicks (+/-0.1 each) on one product, then Apply.
    Price {
        category: u32,
        slot: usize,
        steps: i32,
    },
    /// Retail stock arrow clicks on one product, then Apply.
    Stock {
        category: u32,
        slot: usize,
        steps: i32,
    },
    /// Apartment rent arrow clicks, then Apply.
    Rent {
        category: u32,
        steps: i32,
    },
    Sell {
        category: u32,
    },
    /// Buy out a foreign business on a property this player owns.
    Takeover {
        category: u32,
    },
    Demolish {
        category: u32,
    },
    /// Convert to another business type (the panel lists them by label).
    Convert {
        category: u32,
        business: u32,
    },
    /// Open the held event card and press a panel button (default: the
    /// first enabled one).
    Card {
        button: Option<u32>,
    },
    /// A card's production city-pick target selection.
    CardTarget {
        category: u32,
        building: Option<u32>,
    },
    Rights {
        category: u32,
    },
    Chat {
        text: String,
    },
    /// Press the auction room's no-bid button once, if enabled.
    AuctionLeave,
    /// Click one of the authored bid increments: 50, 100 or 500.
    AuctionBid {
        increment: u32,
    },
    /// Pass this turn while remaining in the auction.
    AuctionPass,
}
impl Action {
    pub fn is_auction(&self) -> bool {
        matches!(
            self,
            Self::AuctionLeave | Self::AuctionBid { .. } | Self::AuctionPass
        )
    }
    pub fn name(&self) -> &'static str {
        match self {
            Self::Buy { .. } => "buy",
            Self::Offer { .. } => "offer",
            Self::Build { .. } => "build",
            Self::Price { .. } => "price",
            Self::Stock { .. } => "stock",
            Self::Rent { .. } => "rent",
            Self::Sell { .. } => "sell",
            Self::PropertySell { .. } => "property-sell",
            Self::Takeover { .. } => "takeover",
            Self::Demolish { .. } => "demolish",
            Self::Convert { .. } => "convert",
            Self::Card { .. } => "card",
            Self::CardTarget { .. } => "card-target",
            Self::Rights { .. } => "rights",
            Self::Chat { .. } => "chat",
            Self::AuctionLeave => "auction-leave",
            Self::AuctionBid { .. } => "auction-bid",
            Self::AuctionPass => "auction-pass",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timed {
    pub tick: u32,
    /// 1-based line in the file, for the output.
    pub line: usize,
    pub action: Action,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Script {
    pub actions: Vec<Timed>,
}

fn number(text: &str, what: &str) -> Result<u32, String> {
    text.parse()
        .map_err(|_| format!("{what} must be a whole number: {text}"))
}
fn category(text: &str) -> Result<u32, String> {
    let category = number(text, "block")?;
    if category >= CATEGORIES {
        return Err(format!("block must be 0 to {}: {text}", CATEGORIES - 1));
    }
    Ok(category)
}
/// Signed arrow clicks: `+3`, `-2` or `3`.
fn steps(text: &str) -> Result<i32, String> {
    let steps: i32 = text
        .strip_prefix('+')
        .unwrap_or(text)
        .parse()
        .map_err(|_| format!("clicks must be a signed whole number: {text}"))?;
    if steps == 0 || steps.unsigned_abs() > 1000 {
        return Err(format!("clicks must be -1000 to 1000 and not 0: {text}"));
    }
    Ok(steps)
}
fn slot(text: &str) -> Result<usize, String> {
    let slot = number(text, "product slot")?;
    if slot >= 6 {
        return Err(format!("product slot must be 0 to 5: {text}"));
    }
    Ok(slot as usize)
}

fn parse_action(name: &str, args: &[&str], rest: &str) -> Result<Action, String> {
    let arity = |min: usize, max: usize| {
        if (min..=max).contains(&args.len()) {
            Ok(())
        } else if min == max {
            Err(format!("{name} takes {min} arguments"))
        } else {
            Err(format!("{name} takes {min} to {max} arguments"))
        }
    };
    Ok(match name {
        "auction-bid" => {
            arity(1, 1)?;
            let increment = number(args[0], "bid increment")?;
            if !matches!(increment, 50 | 100 | 500) {
                return Err("bid increment must be 50, 100 or 500".into());
            }
            Action::AuctionBid { increment }
        }
        "auction-pass" => {
            arity(0, 0)?;
            Action::AuctionPass
        }
        "auction-leave" => {
            arity(0, 0)?;
            Action::AuctionLeave
        }
        "buy" | "offer" => {
            arity(1, 2)?;
            let category = category(args[0])?;
            let amount = args.get(1).map(|a| number(a, "amount")).transpose()?;
            if name == "buy" {
                Action::Buy { category, amount }
            } else {
                Action::Offer { category, amount }
            }
        }
        "build" => {
            arity(2, 5)?;
            let business = number(args[1], "business type")?;
            if business >= BUSINESSES {
                return Err(format!("business type must be 0 to {}", BUSINESSES - 1));
            }
            let (mut size, mut height, mut quality) = (None, None, 0);
            for option in &args[2..] {
                if let Some(level) = option.strip_prefix('h') {
                    height = Some(number(level, "height")? as i32);
                } else if let Some(tab) = option.strip_prefix('q') {
                    quality = match number(tab, "quality")? {
                        q @ 0..=2 => q as u8,
                        _ => return Err(format!("quality must be q0, q1 or q2: {option}")),
                    };
                } else if let Some((width, depth)) = option.split_once('x') {
                    let side = |s| number(s, "footprint side").map(|v| v as i32);
                    let footprint = [side(width)?, side(depth)?];
                    if footprint.iter().any(|&v| !(1..=6).contains(&v)) {
                        return Err(format!("footprint sides must be 1 to 6: {option}"));
                    }
                    size = Some(footprint);
                } else {
                    return Err(format!("build option must be WxD, hN or qN: {option}"));
                }
            }
            Action::Build {
                category: category(args[0])?,
                business,
                size,
                height,
                quality,
            }
        }
        "price" | "stock" => {
            arity(3, 3)?;
            let (category, slot, steps) = (category(args[0])?, slot(args[1])?, steps(args[2])?);
            if name == "price" {
                Action::Price {
                    category,
                    slot,
                    steps,
                }
            } else {
                Action::Stock {
                    category,
                    slot,
                    steps,
                }
            }
        }
        "rent" => {
            arity(2, 2)?;
            Action::Rent {
                category: category(args[0])?,
                steps: steps(args[1])?,
            }
        }
        "property-sell" => {
            arity(1, 1)?;
            Action::PropertySell {
                category: category(args[0])?,
            }
        }
        "sell" | "takeover" | "demolish" => {
            arity(1, 1)?;
            let category = category(args[0])?;
            if name == "sell" {
                Action::Sell { category }
            } else if name == "takeover" {
                Action::Takeover { category }
            } else {
                Action::Demolish { category }
            }
        }
        "convert" => {
            arity(2, 2)?;
            let business = number(args[1], "business type")?;
            if business >= BUSINESSES {
                return Err(format!("business type must be 0 to {}", BUSINESSES - 1));
            }
            Action::Convert {
                category: category(args[0])?,
                business,
            }
        }
        "card" => {
            arity(0, 1)?;
            let button = args.first().map(|b| number(b, "card button")).transpose()?;
            if button.is_some_and(|b| b > 3) {
                return Err("card button must be 0 to 3".into());
            }
            Action::Card { button }
        }
        "card-target" => {
            arity(1, 2)?;
            let building = args
                .get(1)
                .map(|b| number(b, "target building"))
                .transpose()?;
            if building.is_some_and(|b| b >= 600) {
                return Err("target building must be 0 to 599".into());
            }
            Action::CardTarget {
                category: category(args[0])?,
                building,
            }
        }
        "rights" => {
            arity(1, 1)?;
            Action::Rights {
                category: category(args[0])?,
            }
        }
        "chat" => {
            if rest.is_empty() {
                return Err("chat needs text".into());
            }
            if !rest.is_ascii() {
                return Err("chat text must be ASCII".into());
            }
            Action::Chat {
                text: rest.to_owned(),
            }
        }
        other => return Err(format!("unknown action {other}")),
    })
}

impl Script {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut actions = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let content = raw.split('#').next().unwrap_or("").trim();
            if content.is_empty() {
                continue;
            }
            let fail = |error: String| format!("line {line}: {error}");
            let mut words = content.split_whitespace();
            let tick = words.next().unwrap_or_default();
            let tick = number(tick, "tick").map_err(fail)?;
            let name = words.next().ok_or_else(|| fail("missing action".into()))?;
            let args: Vec<&str> = words.collect();
            // Chat keeps its text as written after the action name.
            let rest = content.split_once(name).map_or("", |(_, rest)| rest).trim();
            let action = parse_action(name, &args, rest).map_err(fail)?;
            actions.push(Timed { tick, line, action });
        }
        // Stable: actions with the same tick keep their file order.
        actions.sort_by_key(|timed| timed.tick);
        Ok(Self { actions })
    }
}

/// What the game did with one action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Submitted through the production entry point; `detail` says what.
    Applied(String),
    /// The game refused it (no cash, lot taken, panel action hidden, ...).
    Refused(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub applied: u32,
    pub refused: u32,
}

/// A script being played: the next action and the per-kind counts.
#[derive(Debug, Default)]
pub struct Runner {
    script: Script,
    next: usize,
    pub counts: BTreeMap<&'static str, Count>,
}

fn json_string(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            c if (c as u32) < 0x20 => quoted.push_str(&format!("\\u{:04x}", c as u32)),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// The output line for one action. The keys avoid `"result"` and a leading
/// `"tick"`, which mark a played-out result for `--compare`.
pub fn action_line(timed: &Timed, at: u32, outcome: &Outcome) -> String {
    let (word, detail) = match outcome {
        Outcome::Applied(detail) => ("applied", detail),
        Outcome::Refused(reason) => ("refused", reason),
    };
    format!(
        "{{\"action\":\"{}\",\"line\":{},\"due\":{},\"at\":{at},\"outcome\":\"{word}\",\"detail\":{}}}",
        timed.action.name(),
        timed.line,
        timed.tick,
        json_string(detail)
    )
}

impl Runner {
    pub fn new(script: Script) -> Self {
        Self {
            script,
            next: 0,
            counts: BTreeMap::new(),
        }
    }
    /// Run every action due by `tick`, in order, through `apply`, and print
    /// one line each. An `Err` from `apply` is a failure of the game, not a
    /// refusal, and stops the run.
    pub fn run_due(
        &mut self,
        tick: u32,
        apply: impl FnMut(&Action) -> Result<Outcome, String>,
        print: impl FnMut(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        self.run_due_where(tick, |_| true, apply, print)
    }

    /// Keep file order while waiting for the next action's input phase.
    pub fn run_due_where(
        &mut self,
        tick: u32,
        mut ready: impl FnMut(&Action) -> bool,
        mut apply: impl FnMut(&Action) -> Result<Outcome, String>,
        mut print: impl FnMut(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        while let Some(timed) = self.script.actions.get(self.next) {
            if timed.tick > tick || !ready(&timed.action) {
                break;
            }
            self.next += 1;
            let outcome = apply(&timed.action)
                .map_err(|error| format!("action on line {}: {error}", timed.line))?;
            let count = self.counts.entry(timed.action.name()).or_default();
            match outcome {
                Outcome::Applied(_) => count.applied += 1,
                Outcome::Refused(_) => count.refused += 1,
            }
            print(&action_line(timed, tick, &outcome))?;
        }
        Ok(())
    }
    /// Actions still waiting for their tick.
    pub fn pending(&self) -> usize {
        self.script.actions.len() - self.next
    }
    /// `{"actions":{"build":{"applied":1,"refused":0},...},"pending":0}`.
    pub fn summary_line(&self) -> String {
        let kinds: Vec<String> = self
            .counts
            .iter()
            .map(|(name, count)| {
                format!(
                    "\"{name}\":{{\"applied\":{},\"refused\":{}}}",
                    count.applied, count.refused
                )
            })
            .collect();
        format!(
            "{{\"actions\":{{{}}},\"pending\":{}}}",
            kinds.join(","),
            self.pending()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_actions_wait_for_their_own_phase_without_reordering() {
        let mut runner =
            Runner::new(Script::parse("10 price 30 0 +1\n20 auction-pass\n20 rent 8 +1").unwrap());
        let mut applied = Vec::new();
        for (tick, auction_phase) in [
            (10, false),
            (20, false),
            (20, true),
            (20, true),
            (20, false),
        ] {
            runner
                .run_due_where(
                    tick,
                    |a| a.is_auction() == auction_phase,
                    |a| {
                        applied.push(a.name());
                        Ok(Outcome::Applied(String::new()))
                    },
                    |_| Ok(()),
                )
                .unwrap();
        }
        assert_eq!(applied, ["price", "auction-pass", "rent"]);
        assert_eq!(runner.pending(), 0);
    }

    #[test]
    fn auction_leave_runs_once_at_its_total_tick() {
        let mut runner = Runner::new(Script::parse("10000 auction-leave").unwrap());
        let mut calls = 0;
        let mut lines = Vec::new();
        for tick in [9999, 10000, 10000, 10001] {
            runner
                .run_due(
                    tick,
                    |action| {
                        assert_eq!(*action, Action::AuctionLeave);
                        calls += 1;
                        Ok(Outcome::Applied("no-bid".into()))
                    },
                    |line| {
                        lines.push(line.to_owned());
                        Ok(())
                    },
                )
                .unwrap();
        }
        assert_eq!(calls, 1);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("\"due\":10000,\"at\":10000"));
        assert_eq!(runner.pending(), 0);
        assert!(Script::parse("10000 auction-leave 3").is_err());
    }

    #[test]
    fn parses_every_action_with_comments_and_sorts_by_tick() {
        let script = Script::parse(
            "# opening moves\n\
             900 build 12 0 2x3 h2 q1\n\
             200 buy 12        # auction request\n\
             \n\
             200 buy 13 2500\n\
             1400 price 12 0 +3\n\
             1400 stock 12 1 -2\n\
             1400 rent 7 4\n\
             2000 sell 12\n\
             2000 convert 12 3\n\
             2400 demolish 12\n\
             2600 card\n\
             2600 card 3\n\
             3000 offer 20 4000\n\
             3000 chat  hello,  there!\n",
        )
        .unwrap();
        let ticks: Vec<_> = script.actions.iter().map(|t| (t.tick, t.line)).collect();
        assert_eq!(
            ticks,
            [
                (200, 3),
                (200, 5),
                (900, 2),
                (1400, 6),
                (1400, 7),
                (1400, 8),
                (2000, 9),
                (2000, 10),
                (2400, 11),
                (2600, 12),
                (2600, 13),
                (3000, 14),
                (3000, 15)
            ]
        );
        let actions: Vec<_> = script.actions.iter().map(|t| t.action.clone()).collect();
        assert_eq!(
            actions,
            [
                Action::Buy {
                    category: 12,
                    amount: None
                },
                Action::Buy {
                    category: 13,
                    amount: Some(2500)
                },
                Action::Build {
                    category: 12,
                    business: 0,
                    size: Some([2, 3]),
                    height: Some(2),
                    quality: 1
                },
                Action::Price {
                    category: 12,
                    slot: 0,
                    steps: 3
                },
                Action::Stock {
                    category: 12,
                    slot: 1,
                    steps: -2
                },
                Action::Rent {
                    category: 7,
                    steps: 4
                },
                Action::Sell { category: 12 },
                Action::Convert {
                    category: 12,
                    business: 3
                },
                Action::Demolish { category: 12 },
                Action::Card { button: None },
                Action::Card { button: Some(3) },
                Action::Offer {
                    category: 20,
                    amount: Some(4000)
                },
                Action::Chat {
                    text: "hello,  there!".into()
                },
            ]
        );
        let build = Script::parse("5 build 3 41").unwrap();
        assert_eq!(
            build.actions[0].action,
            Action::Build {
                category: 3,
                business: 41,
                size: None,
                height: None,
                quality: 0
            }
        );
    }

    #[test]
    fn rejects_malformed_lines_with_their_line_number() {
        let error = |text: &str| Script::parse(text).unwrap_err();
        assert_eq!(error("x buy 1"), "line 1: tick must be a whole number: x");
        assert_eq!(error("\n10"), "line 2: missing action");
        assert_eq!(error("10 fly 1"), "line 1: unknown action fly");
        assert_eq!(error("10 buy 52"), "line 1: block must be 0 to 51: 52");
        assert_eq!(error("10 buy"), "line 1: buy takes 1 to 2 arguments");
        assert_eq!(error("10 sell 1 2"), "line 1: sell takes 1 arguments");
        assert_eq!(
            error("10 build 1 45"),
            "line 1: business type must be 0 to 44"
        );
        assert_eq!(
            error("10 build 1 2 7x1"),
            "line 1: footprint sides must be 1 to 6: 7x1"
        );
        assert_eq!(
            error("10 build 1 2 q3"),
            "line 1: quality must be q0, q1 or q2: q3"
        );
        assert_eq!(
            error("10 build 1 2 big"),
            "line 1: build option must be WxD, hN or qN: big"
        );
        assert_eq!(
            error("10 price 1 6 +1"),
            "line 1: product slot must be 0 to 5: 6"
        );
        assert_eq!(
            error("10 price 1 0 0"),
            "line 1: clicks must be -1000 to 1000 and not 0: 0"
        );
        assert_eq!(error("10 card 4"), "line 1: card button must be 0 to 3");
        assert_eq!(error("10 chat"), "line 1: chat needs text");
        assert!(Script::parse("# nothing\n\n").unwrap().actions.is_empty());
    }

    #[test]
    fn runner_applies_each_due_action_once_in_order_and_counts_outcomes() {
        let script = Script::parse(
            "100 buy 1\n\
             100 chat \"quoted\"\n\
             300 build 1 0\n\
             500 sell 1\n",
        )
        .unwrap();
        let mut runner = Runner::new(script);
        let mut applied = Vec::new();
        let mut lines = Vec::new();
        let step = |runner: &mut Runner, tick, applied: &mut Vec<_>, lines: &mut Vec<_>| {
            runner.run_due(
                tick,
                |action| {
                    applied.push((tick, action.name()));
                    Ok(match action {
                        Action::Build { .. } => Outcome::Refused("lot taken".into()),
                        _ => Outcome::Applied("sent".into()),
                    })
                },
                |line| {
                    lines.push(line.to_owned());
                    Ok(())
                },
            )
        };
        step(&mut runner, 99, &mut applied, &mut lines).unwrap();
        assert!(applied.is_empty());
        step(&mut runner, 120, &mut applied, &mut lines).unwrap();
        step(&mut runner, 120, &mut applied, &mut lines).unwrap();
        assert_eq!(applied, [(120, "buy"), (120, "chat")]);
        // A peer that jumps past several ticks runs everything due.
        step(&mut runner, 800, &mut applied, &mut lines).unwrap();
        assert_eq!(
            applied[2..],
            [(800, "build"), (800, "sell")],
            "late actions run in order"
        );
        assert_eq!(runner.pending(), 0);
        assert_eq!(
            lines[1],
            "{\"action\":\"chat\",\"line\":2,\"due\":100,\"at\":120,\"outcome\":\"applied\",\"detail\":\"sent\"}"
        );
        assert_eq!(
            lines[2],
            "{\"action\":\"build\",\"line\":3,\"due\":300,\"at\":800,\"outcome\":\"refused\",\"detail\":\"lot taken\"}"
        );
        assert_eq!(
            runner.summary_line(),
            "{\"actions\":{\"build\":{\"applied\":0,\"refused\":1},\"buy\":{\"applied\":1,\"refused\":0},\"chat\":{\"applied\":1,\"refused\":0},\"sell\":{\"applied\":1,\"refused\":0}},\"pending\":0}"
        );
        // A failure of the game stops the run and names the line.
        let mut failing = Runner::new(Script::parse("1 card").unwrap());
        assert_eq!(
            failing.run_due(1, |_| Err("panel lost".into()), |_| Ok(())),
            Err("action on line 1: panel lost".into())
        );
        assert_eq!(json_string("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000a\"");
    }

    #[test]
    fn action_lines_are_not_read_as_hours_results_or_ends() {
        let timed = Timed {
            tick: 5,
            line: 1,
            action: Action::Sell { category: 2 },
        };
        let line = action_line(&timed, 5, &Outcome::Applied("ok".into()));
        assert!(!line.starts_with("{\"tick\":"));
        assert!(!line.contains("\"result\":"));
        assert!(!line.contains("\"shared\":{"));
        assert!(!line.starts_with("{\"end\":"));
    }
}
