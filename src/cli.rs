use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "sakiyomi",
    version,
    about = "Headless client for the saKIYOMI API",
    long_about = "Endpoints that are not supported are absent rather than guessed; run\n\
                  `sakiyomi doctor` to see what the server currently accepts.",
    disable_help_subcommand = true
)]
pub struct Cli {
    #[command(flatten)]
    pub global: Global,

    #[command(subcommand)]
    pub command: Command,
}

/// Flags accepted both before and after the subcommand.
#[derive(Debug, Args, Clone)]
pub struct Global {
    #[arg(long, global = true, value_name = "URL")]
    /// API base URL, defaulting to the public one.
    pub base: Option<String>,

    #[arg(long, global = true, value_name = "TOKEN")]
    /// Session token, sent as `Authorization: Bearer`.
    pub token: Option<String>,

    #[arg(long, global = true, value_name = "PATH")]
    /// Config file path.
    pub config: Option<std::path::PathBuf>,

    #[arg(long, global = true, value_name = "PATH")]
    /// Session state file path.
    pub state: Option<std::path::PathBuf>,

    #[arg(long, global = true, value_name = "PATH")]
    /// Schedule file path.
    pub schedule: Option<std::path::PathBuf>,

    #[arg(long, global = true, value_name = "SECS")]
    /// Request timeout in seconds.
    pub timeout: Option<u64>,

    #[arg(long, global = true)]
    /// Print a table instead of JSON.
    pub table: bool,

    #[arg(long, global = true)]
    /// Show what would be sent and stop.
    pub dry_run: bool,

    #[arg(long, global = true)]
    /// Skip the confirmation prompt.
    pub yes: bool,

    #[arg(long, global = true)]
    /// More detail on stderr.
    pub verbose: bool,
}

impl Global {
    pub fn overrides(&self) -> crate::config::Overrides {
        crate::config::Overrides {
            base: self.base.clone(),
            token: self.token.clone(),
            config: self.config.clone(),
            state: self.state.clone(),
            schedule: self.schedule.clone(),
            timeout_secs: self.timeout,
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Check connectivity, authentication and the public config endpoint.
    Doctor,

    /// Show the signed-in account (GET /me).
    Me,

    /// Public feature flags (GET /config). No authentication needed.
    Config,

    /// Serve MCP over stdio (initialize / tools/list / tools/call).
    Mcp,

    /// Authentication.
    #[command(subcommand)]
    Auth(AuthCmd),

    /// Prediction events.
    #[command(subcommand)]
    Events(EventsCmd),

    /// Your open positions.
    #[command(subcommand)]
    Positions(PositionsCmd),

    /// Missions and their rewards.
    #[command(subcommand)]
    Missions(MissionsCmd),

    /// Point ledger.
    #[command(subcommand)]
    Ledger(LedgerCmd),

    /// Notices.
    #[command(subcommand)]
    Notices(NoticesCmd),

    /// Rankings.
    #[command(subcommand)]
    Rankings(RankingsCmd),

    /// Users.
    #[command(subcommand)]
    Users(UsersCmd),

    /// Buy into an event option. Moves coins.
    Buy(BuyArgs),

    /// Sell a position. Moves coins.
    Sell(SellArgs),

    /// Claim a mission reward. Moves coins.
    Claim(ClaimArgs),

    /// Transfer points to another user.
    Transfer(TransferArgs),

    /// Claim an invite code.
    #[command(name = "invite-claim")]
    InviteClaim(InviteClaimArgs),

    /// Exchange a gift batch.
    #[command(name = "gift-exchange")]
    GiftExchange(GiftExchangeArgs),

    /// Blocked users.
    #[command(subcommand)]
    Blocks(BlocksCmd),

    /// Follow or unfollow a user.
    Follow(FollowArgs),

    /// Block or unblock a user.
    Block(BlockArgs),

    /// The daily login bonus.
    #[command(subcommand)]
    Bonus(BonusCmd),

    /// The wave minigame: play it headlessly and collect its coins.
    #[command(subcommand)]
    Wave(WaveCmd),

    /// The LIVE betting game: 1-minute BTC up/down rounds (GET /btc1m).
    #[command(subcommand)]
    Btc1m(Btc1mCmd),

    /// Create a quiz (POST /quizzes) and inspect the ones you created.
    #[command(subcommand)]
    Quiz(QuizCmd),

    /// Queue a purchase to be sent at a specific time, and run the queue.
    #[command(subcommand)]
    Schedule(ScheduleCmd),
}

#[derive(Debug, Subcommand)]
pub enum ScheduleCmd {
    /// Queue a purchase.
    Add(ScheduleAddArgs),
    /// Show the queue.
    List,
    /// Drop a queued purchase.
    Remove(ScheduleRemoveArgs),
    /// Send the queued purchases that are due.
    Run(ScheduleRunArgs),
    /// Resolve entries whose outcome is unknown.
    Reconcile(ScheduleReconcileArgs),
}

#[derive(Debug, Args)]
pub struct ScheduleAddArgs {
    #[arg(long, value_name = "TIME")]
    pub at: String,
    #[arg(long)]
    /// Event id.
    pub event: String,
    #[arg(long)]
    /// Option id.
    pub option: String,
    #[arg(long, value_name = "COINS")]
    /// Coins to stake.
    pub stake: u64,
}

#[derive(Debug, Args)]
pub struct ScheduleRemoveArgs {
    pub id: String,
}

#[derive(Debug, Args)]
pub struct ScheduleRunArgs {
    #[arg(long)]
    pub once: bool,
    #[arg(long, default_value = "0", value_name = "SECS")]
    pub max_seconds: u64,
}

#[derive(Debug, Args)]
pub struct ScheduleReconcileArgs {
    pub id: String,
    #[arg(long)]
    pub done: bool,
    #[arg(long)]
    pub retry: bool,
}

#[derive(Debug, Subcommand)]
pub enum QuizCmd {
    /// Create a quiz.
    Create(QuizArgs),
    /// List your quizzes.
    List(QuizListArgs),
}

#[derive(Debug, Args)]
pub struct QuizListArgs {
    #[arg(long)]
    /// Filter by status.
    pub status: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum BlocksCmd {
    /// List blocked users.
    List,
}

/// `bonus`: the daily login bonus, which is not an ad.
#[derive(Debug, Subcommand)]
pub enum BonusCmd {
    /// Show today's bonus.
    Status,
}

/// `wave`: the endless-runner whose coins are paid out on a clear.
#[derive(Debug, Subcommand)]
pub enum WaveCmd {
    /// Play the wave minigame.
    Play(WavePlayArgs),
    /// Show minigame progress.
    Status,
}

/// `btc1m`: the 1-minute BTC up/down betting game.
#[derive(Debug, Subcommand)]
pub enum Btc1mCmd {
    /// Show the current round and balance.
    Status,
    /// Place a bet on the next round.
    Bet(Btc1mBetArgs),
    /// Collect a settled win.
    Claim(Btc1mClaimArgs),
    /// Look a bet up by its request id.
    Lookup(Btc1mLookupArgs),
    /// Show the leaderboard.
    Ranking(Btc1mRankingArgs),
}

#[derive(Debug, Args)]
pub struct Btc1mBetArgs {
    #[arg(long, value_name = "DIR")]
    /// `up` or `down`.
    pub dir: String,
    #[arg(long, value_name = "COINS")]
    /// Coins to stake.
    pub stake: u64,
    #[arg(long, default_value = "")]
    pub request_id: String,
}

#[derive(Debug, Args)]
pub struct Btc1mClaimArgs {
    pub round: String,
    #[arg(long, default_value = "coin")]
    /// `coin`, `point` or `trial_point`.
    pub currency: String,
}

#[derive(Debug, Args)]
pub struct Btc1mLookupArgs {
    pub request_id: String,
}

#[derive(Debug, Args)]
pub struct Btc1mRankingArgs {
    #[arg(long, default_value = "daily")]
    /// `daily`, `weekly`, `monthly` or `all`.
    pub period: String,
}
#[derive(Debug, Args)]
pub struct WavePlayArgs {
    #[arg(long, default_value = "2")]
    pub rules_version: u32,
    #[arg(long, default_value = "0")]
    pub wait: u64,
}

#[derive(Debug, Args)]
pub struct QuizArgs {
    #[arg(long)]
    /// Quiz title.
    pub title: String,
    #[arg(long, default_value = "")]
    /// Optional description.
    pub description: String,
    #[arg(long = "option", required = true)]
    pub options: Vec<String>,
    #[arg(long = "prob")]
    pub probs: Vec<u8>,
    #[arg(long)]
    pub closes_at: String,
    #[arg(long)]
    /// Optional image URL.
    pub image_url: Option<String>,
    #[arg(long)]
    /// Optional news URL.
    pub news_url: Option<String>,
    #[arg(long, default_value = "")]
    /// Optional note.
    pub note: String,
}

#[derive(Debug, Args)]
pub struct FollowArgs {
    pub user: String,
    #[arg(long)]
    pub off: bool,
}

#[derive(Debug, Args)]
pub struct BlockArgs {
    pub user: String,
    #[arg(long)]
    pub off: bool,
}

#[derive(Debug, Subcommand)]
pub enum AuthCmd {
    /// Store a session token.
    ImportToken(AuthImportArgs),
    /// Report whether a token is stored.
    Status,
    /// Forget the stored token.
    Logout(AuthLogoutArgs),
}

#[derive(Debug, Args)]
pub struct AuthImportArgs {
    #[arg(long, value_name = "TOKEN")]
    /// Session token, sent as `Authorization: Bearer`.
    pub token: Option<String>,
    #[arg(long)]
    pub stdin: bool,
}

#[derive(Debug, Args)]
pub struct AuthLogoutArgs {
    #[arg(long)]
    pub forget: bool,
}

#[derive(Debug, Subcommand)]
pub enum EventsCmd {
    /// List prediction events.
    List(EventsListArgs),
    /// Show one event's options and probabilities.
    Show(EventsShowArgs),
    /// History of an event's probabilities.
    History(EventsHistoryArgs),
    /// Live board of in-play events.
    Live,
    /// List categories.
    Categories(EventsCategoriesArgs),
    /// List subcategories of a category.
    Subcategories(EventsSubcategoriesArgs),
    /// The up/down market for a symbol.
    Updown(EventsUpdownArgs),
}

#[derive(Debug, Args)]
pub struct EventsListArgs {
    #[arg(long, value_delimiter = ',')]
    pub ids: Vec<String>,
    #[arg(long)]
    pub trial: bool,
    #[arg(long, value_name = "POINTS")]
    /// Coins to stake.
    pub stake: Option<u64>,
}

#[derive(Debug, Args)]
pub struct EventsShowArgs {
    pub id: String,
}

#[derive(Debug, Args)]
pub struct EventsHistoryArgs {
    pub id: String,
    #[arg(long, default_value = "1w")]
    /// Window such as `1d`, `1w` or `1m`; anything else returns the whole history.
    pub period: String,
}

#[derive(Debug, Args)]
pub struct EventsCategoriesArgs {
    #[arg(long)]
    pub trial: bool,
}

#[derive(Debug, Args)]
pub struct EventsSubcategoriesArgs {
    pub category: String,
}

#[derive(Debug, Args)]
pub struct EventsUpdownArgs {
    pub sym: String,
    #[arg(long)]
    pub live: bool,
}

#[derive(Debug, Subcommand)]
pub enum PositionsCmd {
    /// List your positions.
    List(PositionsListArgs),
    /// Collect a settled payout.
    Claim(PositionsClaimArgs),
}

#[derive(Debug, Args)]
pub struct PositionsClaimArgs {
    pub position: String,
    #[arg(long, default_value = "point")]
    /// `coin`, `point` or `trial_point`.
    pub currency: String,
    #[arg(long)]
    pub keep_going: bool,
}

#[derive(Debug, Args)]
pub struct PositionsListArgs {
    #[arg(long, default_value = "active")]
    /// `active` or `result`.
    pub tab: String,
}

#[derive(Debug, Subcommand)]
pub enum MissionsCmd {
    /// List missions and their rewards.
    List,
}

#[derive(Debug, Subcommand)]
pub enum LedgerCmd {
    /// Show the ledger.
    List(LedgerListArgs),
}

#[derive(Debug, Args)]
pub struct LedgerListArgs {
    #[arg(long, default_value = "coin")]
    /// `coin`, `point` or `trial_point`.
    pub currency: String,
}

#[derive(Debug, Subcommand)]
pub enum NoticesCmd {
    /// List notices.
    List,
}

#[derive(Debug, Subcommand)]
pub enum RankingsCmd {
    /// Show the profit leaderboard.
    List(RankingsListArgs),
}

#[derive(Debug, Args)]
pub struct RankingsListArgs {
    #[arg(long, default_value = "weekly")]
    /// `daily`, `weekly`, `monthly` or `all`.
    pub period: String,
}

#[derive(Debug, Subcommand)]
pub enum UsersCmd {
    /// Show a user's profile.
    Show(UsersShowArgs),
    /// Show a user's positions.
    Positions(UsersPositionsArgs),
}

#[derive(Debug, Args)]
pub struct UsersShowArgs {
    pub user: String,
    #[arg(long, default_value = "1d")]
    /// Window such as `1d`, `1w` or `1m`; anything else returns the whole history.
    pub period: String,
}

#[derive(Debug, Args)]
pub struct UsersPositionsArgs {
    pub user: String,
    #[arg(long, default_value = "open")]
    /// `open` for unsettled positions, `result` for won and lost.
    pub tab: String,
}

#[derive(Debug, Args)]
pub struct BuyArgs {
    #[arg(long)]
    /// Event id.
    pub event: String,
    #[arg(long)]
    /// Option id.
    pub option: String,
    #[arg(long)]
    /// Coins to stake.
    pub stake: u64,
}

impl BuyArgs {
    pub fn board_request(&self, api: &crate::client::Api) -> crate::wire::WireRequest {
        api.event(&self.event)
    }
}

#[derive(Debug, Args)]
pub struct SellArgs {
    pub position: String,
}

#[derive(Debug, Args)]
pub struct ClaimArgs {
    pub mission: String,
}

#[derive(Debug, Args)]
pub struct TransferArgs {
    #[arg(long)]
    /// Recipient.
    pub to: String,
    #[arg(long)]
    /// Points to transfer.
    pub amount: u64,
    #[arg(long, default_value = "")]
    /// Message attached to the transfer.
    pub message: String,
}

#[derive(Debug, Args)]
pub struct InviteClaimArgs {
    pub code: String,
}

#[derive(Debug, Args)]
pub struct GiftExchangeArgs {
    #[arg(long)]
    pub batch: String,
    #[arg(long)]
    pub items: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn global_flag_before_subcommand_parses() {
        let c = Cli::try_parse_from(["sakiyomi", "--token", "abc", "events", "list"]).unwrap();
        assert_eq!(c.global.token.as_deref(), Some("abc"));
    }

    #[test]
    fn global_flag_after_subcommand_parses() {
        let c = Cli::try_parse_from(["sakiyomi", "events", "list", "--table"]).unwrap();
        assert!(c.global.table);
    }

    #[test]
    fn unknown_flag_is_rejected() {
        assert!(Cli::try_parse_from(["sakiyomi", "events", "list", "--bogus"]).is_err());
    }

    #[test]
    fn there_is_no_charge_command() {
        // /charge is a screen, not an API path; guard against reintroducing it.
        assert!(Cli::try_parse_from(["sakiyomi", "charge"]).is_err());
    }

    #[test]
    fn buy_requires_all_three_arguments() {
        assert!(Cli::try_parse_from(["sakiyomi", "buy", "--event", "e1"]).is_err());
        let c = Cli::try_parse_from([
            "sakiyomi", "buy", "--event", "e1", "--option", "o1", "--stake", "100",
        ])
        .unwrap();
        match c.command {
            Command::Buy(b) => {
                assert_eq!(b.event, "e1");
                assert_eq!(b.option, "o1");
                assert_eq!(b.stake, 100);
            }
            other => panic!("expected Buy, got {:?}", other),
        }
    }
    /// Every `sakiyomi ...` line in the README must parse.
    ///
    /// The README is shortened by hand, which is exactly how four commands once
    /// ended up with flags the CLI does not have. Angles in `<>` are replaced with
    /// a dummy value so they also exercise the positional arguments.
    #[test]
    fn readme_commands_all_parse() {
        let readme = include_str!("../README.md");
        let mut checked = 0;
        let mut failures = Vec::new();

        for line in readme.lines() {
            let trimmed = line.trim();
            let Some(rest) = trimmed.strip_prefix("sakiyomi ") else {
                continue;
            };
            // A trailing `# note` is documentation; parse the part before it.
            let rest = rest.split('#').next().unwrap_or("").trim();
            if rest.is_empty() {
                continue;
            }

            let mut argv: Vec<String> = vec!["sakiyomi".to_string()];
            for token in rest.split_whitespace() {
                if token.starts_with('<') && token.ends_with('>') {
                    // Positional placeholders: numeric ones need a number to parse.
                    let numeric =
                        token.contains("id") || token.contains("amount") || token.contains("n>");
                    argv.push(if numeric {
                        "10".to_string()
                    } else {
                        "x".to_string()
                    });
                } else if token == "{}" {
                    argv.push("{}".to_string());
                } else if token.starts_with('$') {
                    argv.push("token".to_string());
                } else {
                    argv.push(token.to_string());
                }
            }

            // `mcp` reads stdin and would block, so only its parse is checked.
            match Cli::try_parse_from(&argv) {
                Ok(_) => checked += 1,
                Err(e) => failures.push(format!("{trimmed} -> {e}")),
            }
        }

        assert!(
            checked >= 20,
            "expected the README to document commands, found {checked}"
        );
        assert!(
            failures.is_empty(),
            "README commands that do not parse:\n{}",
            failures.join("\n")
        );
    }

    /// The README must not document a flag that the CLI does not define.
    ///
    /// A missing subcommand (`ledger` without `list`) is caught by the parse test;
    /// this one catches a wrong flag name on its own.
    #[test]
    fn readme_flags_exist_in_the_cli() {
        let readme = include_str!("../README.md");
        let mut names: Vec<String> = Vec::new();
        fn collect(cmd: &clap::Command, out: &mut Vec<String>) {
            for arg in cmd.get_arguments() {
                out.push(arg.get_id().to_string());
                if let Some(long) = arg.get_long() {
                    out.push(long.to_string());
                }
            }
            for sub in cmd.get_subcommands() {
                out.push(sub.get_name().to_string());
                collect(sub, out);
            }
        }
        collect(&Cli::command(), &mut names);
        let mut unknown = Vec::new();
        for line in readme.lines() {
            let trimmed = line.trim();
            let Some(rest) = trimmed.strip_prefix("sakiyomi ") else {
                continue;
            };
            for token in rest.split_whitespace() {
                if let Some(flag) = token.strip_prefix("--") {
                    if !names.iter().any(|n| n == flag) && token != "--" {
                        unknown.push(format!("{trimmed} -> --{flag}"));
                    }
                }
            }
        }
        assert!(
            unknown.is_empty(),
            "README flags absent from the CLI:\n{}",
            unknown.join("\n")
        );
    }
}
