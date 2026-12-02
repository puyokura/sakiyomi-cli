mod cli;
mod client;
mod config;
mod doctor;
mod estimate;
mod guard;
mod import;
mod mcp;
mod output;
mod schedule;
mod session;
mod transport;
mod wave;
mod wire;

use std::io::IsTerminal;

use clap::Parser;

use cli::{Cli, Command};
use client::Api;
use config::Settings;
use session::Session;
use transport::Transport;
use wire::WireRequest;

mod code {
    pub const OK: i32 = 0;
    pub const FAILED: i32 = 1;
    pub const USAGE: i32 = 2;
    pub const DECLINED: i32 = 3;
    pub const AUTH: i32 = 6;
    pub const NOT_SENT: i32 = 4;
    pub const OUTCOME_UNKNOWN: i32 = 5;
}

fn main() {
    let cli = Cli::parse();
    std::process::exit(run(cli));
}

fn run(cli: Cli) -> i32 {
    let (settings, origins) = match config::resolve(&cli.global.overrides()) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("config error: {}", e);
            return code::FAILED;
        }
    };

    if cli.global.verbose {
        eprintln!("base = {}", settings.base);
        for (k, src) in &origins {
            eprintln!("{:<14} <- {}", k, src.label());
        }
    }

    match cli.command {
        Command::Doctor => cmd_doctor(&settings, origins, &cli.global),
        Command::Me => read(&settings, &cli.global, |api| api.me()),
        Command::Config => read(&settings, &cli.global, |api| api.config()),
        Command::Mcp => mcp::serve(settings),
        Command::Auth(c) => cmd_auth(c, &settings, &cli.global),
        Command::Events(c) => cmd_events(c, &settings, &cli.global),
        Command::Positions(c) => cmd_positions(c, &settings, &cli.global),
        Command::Missions(c) => cmd_missions(c, &settings, &cli.global),
        Command::Ledger(c) => cmd_ledger(c, &settings, &cli.global),
        Command::Notices(c) => cmd_notices(c, &settings, &cli.global),
        Command::Rankings(c) => cmd_rankings(c, &settings, &cli.global),
        Command::Users(c) => cmd_users(c, &settings, &cli.global),
        Command::Blocks(c) => cmd_blocks(c, &settings, &cli.global),
        Command::Follow(a) => cmd_follow(a, &settings, &cli.global),
        Command::Block(a) => cmd_block(a, &settings, &cli.global),
        Command::Buy(a) => cmd_buy(a, &settings, &cli.global),
        Command::Sell(a) => cmd_sell(a, &settings, &cli.global),
        Command::Claim(a) => cmd_claim(a, &settings, &cli.global),
        Command::Transfer(a) => cmd_transfer(a, &settings, &cli.global),
        Command::InviteClaim(a) => cmd_invite_claim(a, &settings, &cli.global),
        Command::GiftExchange(a) => cmd_gift_exchange(a, &settings, &cli.global),
        Command::Bonus(c) => cmd_bonus(c, &settings, &cli.global),
        Command::Wave(c) => cmd_wave(c, &settings, &cli.global),
        Command::Btc1m(c) => cmd_btc1m(c, &settings, &cli.global),
        Command::Quiz(c) => cmd_quiz(c, &settings, &cli.global),
        Command::Schedule(c) => cmd_schedule(c, &settings, &cli.global),
    }
}

fn make_transport(settings: &Settings, g: &cli::Global, session: &Session) -> Transport {
    let token = g
        .token
        .clone()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| settings.token.clone().filter(|t| !t.trim().is_empty()))
        .or_else(|| session.token().map(|s| s.to_string()));
    Transport::new(
        settings.base.clone(),
        token,
        std::time::Duration::from_secs(settings.timeout_secs),
    )
}

fn has_any_token(settings: &Settings, g: &cli::Global, session: &Session) -> bool {
    g.token.as_deref().is_some_and(|t| !t.trim().is_empty())
        || settings
            .token
            .as_deref()
            .is_some_and(|t| !t.trim().is_empty())
        || session.token().is_some()
}

fn load_session(settings: &Settings) -> Result<Session, i32> {
    match session::load(&settings.state_path) {
        Ok(s) => Ok(s),
        Err(e) => {
            eprintln!("state error: {}", e);
            eprintln!("hint: delete the file or pass --state to use another path");
            Err(code::FAILED)
        }
    }
}

fn emit(g: &cli::Global, body: &serde_json::Value) {
    if g.table {
        print!("{}", output::to_table(body));
    } else {
        println!("{}", output::to_json(body));
    }
}

fn perform(
    settings: &Settings,
    g: &cli::Global,
    req: &WireRequest,
) -> (i32, Option<serde_json::Value>) {
    perform_with(settings, g, req, true)
}

fn perform_with(
    settings: &Settings,
    g: &cli::Global,
    req: &WireRequest,
    print: bool,
) -> (i32, Option<serde_json::Value>) {
    let session = match load_session(settings) {
        Ok(s) => s,
        Err(c) => return (c, None),
    };
    let transport = make_transport(settings, g, &session);

    let resp = match transport.send(req) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {}", e);
            return (code::FAILED, None);
        }
    };

    match client::classify(resp, transport.has_token(), req.path == "/login") {
        Ok(r) => {
            if print {
                emit(g, &r.body);
            }
            (code::OK, Some(r.body))
        }
        Err(e) => {
            eprintln!("error: {}", e);
            let c = match &e {
                client::ApiError::Unauthorized { .. } => code::AUTH,
                client::ApiError::Status {
                    status: 401, body, ..
                } => {
                    if print {
                        emit(g, body);
                    }
                    code::AUTH
                }
                client::ApiError::Status { body, .. } => {
                    if print {
                        emit(g, body);
                    }
                    code::FAILED
                }
                client::ApiError::Transport(_) => code::FAILED,
            };
            (c, None)
        }
    }
}

fn read<F>(settings: &Settings, g: &cli::Global, build: F) -> i32
where
    F: FnOnce(&Api) -> WireRequest,
{
    read_body(settings, g, build).0
}

fn read_body<F>(settings: &Settings, g: &cli::Global, build: F) -> (i32, Option<serde_json::Value>)
where
    F: FnOnce(&Api) -> WireRequest,
{
    let api = Api::new(settings.app_version.clone());
    let req = build(&api);
    if g.dry_run {
        let session = load_session(settings).unwrap_or_default();
        let transport = make_transport(settings, g, &session);
        print!(
            "{}",
            guard::describe(&req, transport.base(), session.token())
        );
        return (code::OK, None);
    }
    perform(settings, g, &req)
}

fn cmd_doctor(
    settings: &Settings,
    origins: Vec<(&'static str, config::Source)>,
    g: &cli::Global,
) -> i32 {
    let session = match load_session(settings) {
        Ok(s) => s,
        Err(c) => return c,
    };
    let mut effective = session.clone();
    if let Some(t) = g.token.clone().filter(|t| !t.trim().is_empty()) {
        effective.session_token = Some(t);
        effective.acquired_via = Some("injected".into());
    }
    let report = doctor::run(settings, origins, &effective);
    print!("{}", report.to_text());
    if report.all_required_ok() {
        code::OK
    } else {
        code::FAILED
    }
}

fn cmd_auth(c: cli::AuthCmd, settings: &Settings, g: &cli::Global) -> i32 {
    match c {
        cli::AuthCmd::Status => {
            let session = match load_session(settings) {
                Ok(s) => s,
                Err(c) => return c,
            };
            let view = serde_json::json!({
                "base": settings.base,
                "state_path": settings.state_path.display().to_string(),
                "token_present": session.token().is_some(),
                "token_length": session.token_len(),
                "auth_provider": session.auth_provider,
                "acquired_via": session.acquired_via,
            });
            emit(g, &view);
            code::OK
        }
        cli::AuthCmd::ImportToken(args) => import::import_token(settings, g, &args),
        cli::AuthCmd::Logout(args) => cmd_logout(args, settings, g),
    }
}

fn cmd_logout(args: cli::AuthLogoutArgs, settings: &Settings, g: &cli::Global) -> i32 {
    let session = match load_session(settings) {
        Ok(s) => s,
        Err(c) => return c,
    };
    if session.token().is_none() {
        println!(
            "{}",
            output::to_json(&serde_json::json!({"ok": true, "note": "no session stored"}))
        );
        return code::OK;
    }
    let api = Api::new(settings.app_version.clone());
    let req = api.logout();

    if g.dry_run {
        let transport = make_transport(settings, g, &session);
        print!(
            "{}",
            guard::describe(&req, transport.base(), session.token())
        );
        return code::OK;
    }

    let transport = make_transport(settings, g, &session);
    let server_ok = match transport.send(&req) {
        Ok(r) if (200..300).contains(&r.status) => true,
        Ok(r) => {
            eprintln!("warning: POST /logout returned HTTP {}", r.status);
            false
        }
        Err(e) => {
            eprintln!("warning: POST /logout failed: {}", e);
            false
        }
    };

    if !server_ok && !args.forget {
        eprintln!("local session kept; pass --forget to remove it anyway");
        return code::FAILED;
    }
    match session::clear(&settings.state_path) {
        Ok(()) => {
            emit(
                g,
                &serde_json::json!({
                    "ok": true,
                    "server": if server_ok { "accepted" } else { "call failed" },
                    "local_session": "cleared",
                }),
            );
            code::OK
        }
        Err(e) => {
            eprintln!("error: {}", e);
            code::FAILED
        }
    }
}

const MAX_IDS_PER_REQUEST: usize = 50;

fn cmd_events_list(a: cli::EventsListArgs, settings: &Settings, g: &cli::Global) -> i32 {
    if a.stake == Some(0) {
        eprintln!("error: --stake must be greater than 0");
        return code::USAGE;
    }
    if a.ids.is_empty() {
        return read_annotated(settings, g, a.stake, |api| api.events(None, a.trial));
    }
    if a.ids.len() <= MAX_IDS_PER_REQUEST {
        return read_annotated(settings, g, a.stake, |api| {
            api.events(Some(&a.ids), a.trial)
        });
    }
    if g.dry_run {
        let session = load_session(settings).unwrap_or_default();
        let transport = make_transport(settings, g, &session);
        for (i, chunk) in a.ids.chunks(MAX_IDS_PER_REQUEST).enumerate() {
            let api = Api::new(settings.app_version.clone());
            let req = api.events(Some(chunk), a.trial);
            eprintln!(
                "-- batch {}/{} ({} ids)",
                i + 1,
                a.ids.len().div_ceil(MAX_IDS_PER_REQUEST),
                chunk.len()
            );
            print!(
                "{}",
                guard::describe(&req, transport.base(), session.token())
            );
        }
        eprintln!("dry-run: nothing was sent");
        return code::OK;
    }

    let chunks: Vec<&[String]> = a.ids.chunks(MAX_IDS_PER_REQUEST).collect();
    let mut merged: Vec<serde_json::Value> = Vec::new();
    let mut shape: Option<serde_json::Value> = None;
    let mut failed = 0;
    for (i, chunk) in chunks.iter().enumerate() {
        let api = Api::new(settings.app_version.clone());
        let req = api.events(Some(chunk), a.trial);
        let (rc, body) = perform_with(settings, g, &req, false);
        let Some(body) = body else {
            eprintln!(
                "error: batch {} of {} ({} ids) failed; nothing was printed for it",
                i + 1,
                chunks.len(),
                chunk.len()
            );
            failed += 1;
            continue;
        };
        if let Some(list) = body.get("events").and_then(|v| v.as_array()) {
            merged.extend(list.iter().cloned());
        }
        if shape.is_none() {
            shape = Some(body);
        } else if let Some(next) = body.get("next_ids") {
            let _ = next;
        }
        let _ = rc;
    }

    if failed > 0 {
        eprintln!("error: {} of {} batches failed", failed, chunks.len());
        return code::FAILED;
    }

    let mut out = shape.unwrap_or_else(|| serde_json::json!({ "events": [] }));
    if let Some(obj) = out.as_object_mut() {
        obj.insert("events".to_string(), serde_json::Value::Array(merged));
    }
    if let Some(stake) = a.stake {
        estimate::annotate_events(&mut out, stake);
    }
    emit(g, &out);
    code::OK
}

fn read_annotated<F>(settings: &Settings, g: &cli::Global, stake: Option<u64>, build: F) -> i32
where
    F: FnOnce(&Api) -> WireRequest,
{
    let api = Api::new(settings.app_version.clone());
    let req = build(&api);
    if g.dry_run {
        let session = load_session(settings).unwrap_or_default();
        let transport = make_transport(settings, g, &session);
        print!(
            "{}",
            guard::describe(&req, transport.base(), session.token())
        );
        return code::OK;
    }
    let (rc, body) = perform_with(settings, g, &req, false);
    if rc != code::OK {
        return rc;
    }
    let Some(mut body) = body else {
        return rc;
    };
    if let Some(stake) = stake {
        estimate::annotate_events(&mut body, stake);
    }
    emit(g, &body);
    rc
}

fn cmd_events_updown(a: cli::EventsUpdownArgs, settings: &Settings, g: &cli::Global) -> i32 {
    let sym = match resolve_updown_sym(&a.sym, settings, g) {
        Ok(s) => s,
        Err(rc) => return rc,
    };
    if sym != a.sym {
        eprintln!("note: {} is an event id; its symbol is {}", a.sym, sym);
    }
    read(settings, g, |api| api.updown(&sym, a.live))
}

fn resolve_updown_sym(arg: &str, settings: &Settings, g: &cli::Global) -> Result<String, i32> {
    if !arg.chars().all(|c| c.is_ascii_digit()) {
        return Ok(arg.to_string());
    }
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.event(arg)
    };
    if g.dry_run {
        let session = load_session(settings).unwrap_or_default();
        let transport = make_transport(settings, g, &session);
        print!(
            "{}",
            guard::describe(&req, transport.base(), session.token())
        );
        eprintln!("dry-run: nothing was sent");
        return Err(code::OK);
    }
    let (rc, body) = perform_with(settings, g, &req, false);
    if rc != code::OK {
        return Err(rc);
    }
    let Some(body) = body else {
        return Err(code::FAILED);
    };
    let subcategory = body
        .get("event")
        .and_then(|e| e.get("subcategory"))
        .and_then(|s| s.as_str())
        .unwrap_or("");
    match Api::updown_symbol_for(subcategory) {
        Some(sym) => Ok(sym.to_string()),
        None => {
            eprintln!(
                "error: event {} has subcategory {:?}, which has no known market symbol; \
                 pass the symbol instead (e.g. `events updown btc`)",
                arg, subcategory
            );
            Err(code::USAGE)
        }
    }
}
fn cmd_events(c: cli::EventsCmd, settings: &Settings, g: &cli::Global) -> i32 {
    match c {
        cli::EventsCmd::List(a) => cmd_events_list(a, settings, g),
        cli::EventsCmd::Show(a) => {
            let (rc, body) = read_body(settings, g, |api| api.event(&a.id));
            if rc == code::OK {
                let missing = body
                    .as_ref()
                    .map(|b| b.get("event").is_none())
                    .unwrap_or(false);
                if missing {
                    eprintln!("error: response contained no 'event' object");
                    return code::FAILED;
                }
            }
            rc
        }
        cli::EventsCmd::History(a) => read(settings, g, |api| api.event_history(&a.id, &a.period)),
        cli::EventsCmd::Live => read(settings, g, |api| api.live_board()),
        cli::EventsCmd::Categories(a) => read(settings, g, |api| api.categories(a.trial)),
        cli::EventsCmd::Subcategories(a) => read(settings, g, |api| api.subcategories(&a.category)),
        cli::EventsCmd::Updown(a) => cmd_events_updown(a, settings, g),
    }
}

fn cmd_positions(c: cli::PositionsCmd, settings: &Settings, g: &cli::Global) -> i32 {
    match c {
        cli::PositionsCmd::List(a) => read(settings, g, |api| api.positions(&a.tab)),
        cli::PositionsCmd::Claim(a) => cmd_positions_claim(a, settings, g),
        cli::PositionsCmd::Stats(a) => cmd_positions_stats(a, settings, g),
    }
}

/// `positions stats`: sum the settled positions the list returns.
///
/// The server answers at most 100 rows and ignores `limit`, `offset`, `cursor` and
/// `before` (all measured), so this reports the window it actually saw rather than a
/// lifetime total. Callers get `counted` and `oldest` so the span is explicit.
/// `ledger stats`: sum the ledger entries the list returns.
///
/// Same 100-row window as `positions stats`: the server ignores paging parameters, so
/// the totals cover the returned span and `oldest` states where it starts.
fn cmd_ledger_stats(a: cli::LedgerStatsArgs, settings: &Settings, g: &cli::Global) -> i32 {
    if !matches!(a.currency.as_str(), "coin" | "point" | "trial_point") {
        eprintln!("error: --currency must be coin, point or trial_point");
        return code::USAGE;
    }
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.ledger(&a.currency)
    };
    if g.dry_run {
        let session = load_session(settings).unwrap_or_default();
        let transport = make_transport(settings, g, &session);
        print!(
            "{}",
            guard::describe(&req, transport.base(), session.token())
        );
        eprintln!("dry-run: nothing was sent");
        return code::OK;
    }
    let (rc, body) = perform_with(settings, g, &req, false);
    if rc != code::OK {
        return rc;
    }
    let Some(body) = body else {
        return rc;
    };
    let rows = match body.get("entries").and_then(|v| v.as_array()) {
        Some(r) => r,
        None => {
            eprintln!("error: response contained no 'entries' array");
            return code::FAILED;
        }
    };

    let mut positive = 0i64;
    let mut negative = 0i64;
    let mut net = 0i64;
    let mut reasons: Vec<(String, i64, i64)> = Vec::new();
    let mut oldest: Option<&str> = None;
    let mut newest_balance: Option<u64> = None;

    for row in rows {
        let delta = row.get("delta").and_then(|v| v.as_i64()).unwrap_or(0);
        net += delta;
        if delta >= 0 {
            positive += delta;
        } else {
            negative += delta.abs();
        }
        let reason = row
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        match reasons.iter_mut().find(|(r, _, _)| *r == reason) {
            Some(entry) => {
                entry.1 += 1;
                entry.2 += delta;
            }
            None => reasons.push((reason, 1, delta)),
        }
        if let Some(at) = row.get("created_at").and_then(|v| v.as_str()) {
            if oldest.is_none_or(|o| at < o) {
                oldest = Some(at);
            }
            if newest_balance.is_none() {
                newest_balance = row.get("balance_after").and_then(|v| v.as_u64());
            }
        }
    }

    reasons.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    let by_reason: Vec<serde_json::Value> = reasons
        .iter()
        .map(|(r, n, d)| serde_json::json!({"reason": r, "count": n, "delta": d}))
        .collect();

    let summary = serde_json::json!({
        "currency": a.currency,
        "counted": rows.len(),
        "oldest": oldest,
        "balance": newest_balance,
        "credit": positive,
        "debit": negative,
        "net": net,
        "by_reason": by_reason,
        "window_note": "the server returns at most 100 rows and ignores paging parameters",
    });
    emit(g, &summary);
    code::OK
}
fn cmd_positions_stats(a: cli::PositionsStatsArgs, settings: &Settings, g: &cli::Global) -> i32 {
    if !matches!(a.tab.as_str(), "result" | "active") {
        eprintln!("error: --tab must be result or active");
        return code::USAGE;
    }
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.positions(&a.tab)
    };
    if g.dry_run {
        let session = load_session(settings).unwrap_or_default();
        let transport = make_transport(settings, g, &session);
        print!(
            "{}",
            guard::describe(&req, transport.base(), session.token())
        );
        eprintln!("dry-run: nothing was sent");
        return code::OK;
    }
    let (rc, body) = perform_with(settings, g, &req, false);
    if rc != code::OK {
        return rc;
    }
    let Some(body) = body else {
        return rc;
    };
    let rows = match body.get("positions").and_then(|v| v.as_array()) {
        Some(r) => r,
        None => {
            eprintln!("error: response contained no 'positions' array");
            return code::FAILED;
        }
    };

    let mut won = 0u64;
    let mut lost = 0u64;
    let mut other = 0u64;
    let mut stake = 0u64;
    let mut payout = 0u64;
    let mut sold = 0u64;
    let mut unclaimed = 0u64;
    let mut oldest: Option<&str> = None;

    for row in rows {
        match row.get("status").and_then(|v| v.as_str()).unwrap_or("") {
            "won" => won += 1,
            "lost" => lost += 1,
            _ => other += 1,
        }
        stake += row.get("stake").and_then(|v| v.as_u64()).unwrap_or(0);
        payout += row.get("payout").and_then(|v| v.as_u64()).unwrap_or(0);
        sold += row.get("sold_value").and_then(|v| v.as_u64()).unwrap_or(0);
        if row.get("unclaimed").and_then(|v| v.as_u64()).unwrap_or(0) > 0 {
            unclaimed += 1;
        }
        if let Some(at) = row.get("created_at").and_then(|v| v.as_str()) {
            if oldest.is_none_or(|o| at < o) {
                oldest = Some(at);
            }
        }
    }

    let net = payout as i64 + sold as i64 - stake as i64;
    let summary = serde_json::json!({
        "tab": a.tab,
        "counted": rows.len(),
        "oldest": oldest,
        "won": won,
        "lost": lost,
        "other": other,
        "stake": stake,
        "payout": payout,
        "sold": sold,
        "net": net,
        "unclaimed": unclaimed,
        "window_note": "the server returns at most 100 rows and ignores paging parameters",
    });
    emit(g, &summary);
    code::OK
}
fn cmd_positions_claim(a: cli::PositionsClaimArgs, settings: &Settings, g: &cli::Global) -> i32 {
    if a.currency != "point" && a.currency != "coin" {
        eprintln!("error: --currency must be 'point' or 'coin'");
        return code::USAGE;
    }

    if a.position == "all" {
        let list_req = {
            let api = Api::new(settings.app_version.clone());
            api.positions("result")
        };
        if g.dry_run {
            let session = load_session(settings).unwrap_or_default();
            let transport = make_transport(settings, g, &session);
            print!(
                "{}",
                guard::describe(&list_req, transport.base(), session.token())
            );
            eprintln!("dry-run: nothing was sent");
            return code::OK;
        }
        let (rc, body) = perform_with(settings, g, &list_req, false);
        if rc != code::OK {
            return rc;
        }
        let Some(body) = body else {
            return if g.dry_run { code::OK } else { code::FAILED };
        };
        let pending: Vec<String> = body
            .get("positions")
            .and_then(|v| v.as_array())
            .map(|rows| {
                rows.iter()
                    .filter(|p| {
                        p.get("status").and_then(|s| s.as_str()) == Some("won")
                            && p.get("unclaimed").and_then(|u| u.as_i64()) == Some(1)
                    })
                    .filter_map(|p| {
                        p.get("id")
                            .and_then(|id| id.as_i64())
                            .map(|n| n.to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();

        if pending.is_empty() {
            println!("ok: no unclaimed payouts");
            return code::OK;
        }
        eprintln!(
            "{} unclaimed payout(s): {}",
            pending.len(),
            pending.join(", ")
        );

        let mut failures = 0;
        for id in &pending {
            let req = {
                let api = Api::new(settings.app_version.clone());
                api.claim_position(id, &a.currency)
            };
            let rc = money_action(
                settings,
                g,
                req,
                &format!("claim payout for position {}", id),
                &format!("{} of the payout in {}", a.currency, a.currency),
            );
            if rc == code::OK {
                continue;
            }
            if rc == code::DECLINED {
                eprintln!("stopped at position {}", id);
                return code::DECLINED;
            }
            failures += 1;
            eprintln!("position {} was not collected (exit {})", id, rc);
            if !a.keep_going {
                eprintln!("stopping; pass --keep-going to collect the rest anyway");
                return rc;
            }
        }
        return if failures == 0 {
            code::OK
        } else {
            code::FAILED
        };
    }

    let req = {
        let api = Api::new(settings.app_version.clone());
        api.claim_position(&a.position, &a.currency)
    };
    money_action(
        settings,
        g,
        req,
        &format!("claim payout for position {}", a.position),
        &format!("the payout is credited as {}", a.currency),
    )
}

fn cmd_missions(_c: cli::MissionsCmd, settings: &Settings, g: &cli::Global) -> i32 {
    read(settings, g, |api| api.missions())
}

fn cmd_ledger(c: cli::LedgerCmd, settings: &Settings, g: &cli::Global) -> i32 {
    match c {
        cli::LedgerCmd::Stats(a) => cmd_ledger_stats(a, settings, g),
        cli::LedgerCmd::List(a) => read(settings, g, |api| api.ledger(&a.currency)),
    }
}

fn cmd_notices(_c: cli::NoticesCmd, settings: &Settings, g: &cli::Global) -> i32 {
    read(settings, g, |api| api.notices())
}

fn cmd_rankings(c: cli::RankingsCmd, settings: &Settings, g: &cli::Global) -> i32 {
    match c {
        cli::RankingsCmd::List(a) => read(settings, g, |api| api.rankings(&a.period)),
    }
}

fn cmd_users(c: cli::UsersCmd, settings: &Settings, g: &cli::Global) -> i32 {
    match c {
        cli::UsersCmd::Show(a) => read(settings, g, |api| api.user_profile(&a.user, &a.period)),
        cli::UsersCmd::Positions(a) => read(settings, g, |api| api.user_positions(&a.user, &a.tab)),
    }
}

fn cmd_blocks(c: cli::BlocksCmd, settings: &Settings, g: &cli::Global) -> i32 {
    match c {
        cli::BlocksCmd::List => read(settings, g, |api| api.blocks()),
    }
}

fn cmd_follow(a: cli::FollowArgs, settings: &Settings, g: &cli::Global) -> i32 {
    let verb = if a.off { "unfollow" } else { "follow" };
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.follow(&a.user, a.off)
    };
    state_action(settings, g, req, &format!("{} {}", verb, a.user), verb)
}

fn cmd_block(a: cli::BlockArgs, settings: &Settings, g: &cli::Global) -> i32 {
    let verb = if a.off { "unblock" } else { "block" };
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.block(&a.user, a.off)
    };
    state_action(settings, g, req, &format!("{} {}", verb, a.user), verb)
}

fn state_action(
    settings: &Settings,
    g: &cli::Global,
    req: WireRequest,
    what: &str,
    detail: &str,
) -> i32 {
    let session = match load_session(settings) {
        Ok(s) => s,
        Err(c) => return c,
    };
    let transport = make_transport(settings, g, &session);

    if g.dry_run {
        print!(
            "{}",
            guard::describe(&req, transport.base(), session.token())
        );
        eprintln!("dry-run: nothing was sent");
        return code::OK;
    }
    if !has_any_token(settings, g, &session) {
        eprintln!(
            "error: this action needs a session. Run `sakiyomi auth import-token` or pass --token."
        );
        return code::AUTH;
    }
    if !g.yes && !ask(what, detail) {
        return code::DECLINED;
    }
    perform(settings, g, &req).0
}

fn cmd_bonus(c: cli::BonusCmd, settings: &Settings, g: &cli::Global) -> i32 {
    match c {
        cli::BonusCmd::Status => {
            let req = {
                let api = Api::new(settings.app_version.clone());
                api.ads_reward()
            };
            if g.dry_run {
                let session = load_session(settings).unwrap_or_default();
                let transport = make_transport(settings, g, &session);
                print!(
                    "{}",
                    guard::describe(&req, transport.base(), session.token())
                );
                eprintln!("dry-run: nothing was sent");
                return code::OK;
            }
            let (rc, body) = perform_with(settings, g, &req, false);
            if rc != code::OK {
                return rc;
            }
            let Some(mut body) = body else {
                return rc;
            };
            strip_ad_fields(&mut body);
            emit(g, &body);
            rc
        }
    }
}

pub(crate) fn strip_ad_fields(body: &mut serde_json::Value) {
    const AD_KEYS: [&str; 12] = [
        "enabled",
        "reward_coins",
        "daily_limit",
        "used_today",
        "remaining",
        "unit_id",
        "user_ref",
        "result",
        "win_bonus",
        "win_bonus_coins",
        "minigame_bonus",
        "minigame_bonus_coins",
    ];
    if let Some(obj) = body.as_object_mut() {
        for key in AD_KEYS {
            obj.remove(key);
        }
        obj.remove("ads");
    }
}

fn cmd_wave(c: cli::WaveCmd, settings: &Settings, g: &cli::Global) -> i32 {
    match c {
        cli::WaveCmd::Status => cmd_wave_status(settings, g),
        cli::WaveCmd::Play(a) => cmd_wave_play(a, settings, g),
    }
}

fn cmd_wave_status(settings: &Settings, g: &cli::Global) -> i32 {
    let ads_req = {
        let api = Api::new(settings.app_version.clone());
        api.ads_reward()
    };
    if g.dry_run {
        let session = load_session(settings).unwrap_or_default();
        let transport = make_transport(settings, g, &session);
        print!(
            "{}",
            guard::describe(&ads_req, transport.base(), session.token())
        );
        eprintln!("dry-run: nothing was sent");
        return code::OK;
    }
    let (rc, body) = perform_with(settings, g, &ads_req, false);
    if rc != code::OK {
        return rc;
    }
    let Some(ads) = body else {
        return code::FAILED;
    };

    let ledger_req = {
        let api = Api::new(settings.app_version.clone());
        api.ledger("coin")
    };
    let (lrc, ledger) = perform_with(settings, g, &ledger_req, false);
    let minigame_coins = if lrc == code::OK {
        ledger
            .as_ref()
            .map(|l| crate::schedule::sum_today(l, "minigame"))
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let mut out = ads.clone();
    strip_ad_fields(&mut out);
    if let Some(obj) = out.as_object_mut() {
        obj.insert(
            "minigame".to_string(),
            serde_json::json!({
                "coins_today": minigame_coins.iter().map(|e| e.0).sum::<i64>(),
                "entries": minigame_coins.iter().map(|(_, at)| at.clone()).collect::<Vec<_>>(),

            }),
        );
    }
    emit(g, &out);
    code::OK
}

fn cmd_wave_play(a: cli::WavePlayArgs, settings: &Settings, g: &cli::Global) -> i32 {
    let session = match load_session(settings) {
        Ok(s) => s,
        Err(c) => return c,
    };
    let transport = make_transport(settings, g, &session);

    let start = {
        let api = Api::new(settings.app_version.clone());
        api.minigame_start(a.rules_version)
    };
    if g.dry_run {
        print!(
            "{}",
            guard::describe(&start, transport.base(), session.token())
        );
        eprintln!("dry-run: nothing was sent");
        return code::OK;
    }
    if !has_any_token(settings, g, &session) {
        eprintln!(
            "error: this action needs a session. Pass --token or run `sakiyomi auth import-token`."
        );
        return code::AUTH;
    }

    let started = match transport.send(&start) {
        Ok(r) if (200..300).contains(&r.status) => r,
        Ok(r) => {
            eprintln!(
                "error: POST /minigame/wave/start returned HTTP {}",
                r.status
            );
            let msg = crate::output::to_json(&r.body);
            eprintln!("{}", msg);
            return code::FAILED;
        }
        Err(e) => {
            eprintln!("error: could not start a round: {}", e);
            return code::NOT_SENT;
        }
    };

    let play_id = match started.body.get("play_id").and_then(|v| v.as_u64()) {
        Some(id) => id,
        None => {
            eprintln!("error: the start reply has no play_id");
            return code::FAILED;
        }
    };

    let level = match wave::Level::from_start(&started.body) {
        Some(l) => l,
        None => {
            eprintln!("error: the start reply carries no usable level; refusing to invent one");
            return code::FAILED;
        }
    };

    let taps = match level.solve() {
        Some(t) => t,
        None => {
            eprintln!("error: this level could not be solved; nothing was finished");
            eprintln!("note: the round is left unfinished on the server, which pays nothing");
            return code::FAILED;
        }
    };

    let wait_secs = if a.wait > 0 {
        a.wait
    } else {
        wave::Level::settle_ms(&taps).div_ceil(1000)
    };
    eprintln!(
        "round {}: {} taps, waiting {}s so the replay sees them in the past",
        play_id,
        taps.len(),
        wait_secs
    );
    std::thread::sleep(std::time::Duration::from_secs(wait_secs));

    let finish = {
        let api = Api::new(settings.app_version.clone());
        api.minigame_finish(&play_id.to_string(), &taps)
    };
    let outcome = guard::MoneyGuard::new(&transport, finish, "finish one wave round").run();
    let (rc, msg) = outcome.report();
    println!("{}", strip_video_from_report(&msg));
    if rc == 0 {
        if let Some(note) = no_payout_note(&msg) {
            eprintln!("note: {}", note);
        }
    }

    rc
}

fn cmd_quiz(c: cli::QuizCmd, settings: &Settings, g: &cli::Global) -> i32 {
    match c {
        cli::QuizCmd::List(a) => cmd_quiz_list(a, settings, g),
        cli::QuizCmd::Create(a) => cmd_quiz_create(a, settings, g),
    }
}

fn cmd_quiz_list(a: cli::QuizListArgs, settings: &Settings, g: &cli::Global) -> i32 {
    if let Some(s) = a.status.as_deref() {
        if !matches!(s, "pending" | "approved" | "rejected") {
            eprintln!("error: --status must be pending, approved or rejected");
            return code::USAGE;
        }
    }
    let list_req = {
        let api = Api::new(settings.app_version.clone());
        api.quizzes_mine()
    };
    if g.dry_run {
        let session = load_session(settings).unwrap_or_default();
        let transport = make_transport(settings, g, &session);
        print!(
            "{}",
            guard::describe(&list_req, transport.base(), session.token())
        );
        eprintln!("dry-run: nothing was sent");
        return code::OK;
    }
    let (rc, body) = perform_with(settings, g, &list_req, false);
    if rc != code::OK {
        return rc;
    }
    let Some(mut body) = body else {
        return code::FAILED;
    };
    if let Some(want) = a.status.as_deref() {
        let kept: Vec<serde_json::Value> = body
            .get("quizzes")
            .and_then(|v| v.as_array())
            .map(|rows| {
                rows.iter()
                    .filter(|q| q.get("status").and_then(|s| s.as_str()) == Some(want))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if let Some(obj) = body.as_object_mut() {
            obj.insert("quizzes".to_string(), serde_json::Value::Array(kept));
        }
    }
    emit(g, &body);
    code::OK
}

fn cmd_quiz_create(a: cli::QuizArgs, settings: &Settings, g: &cli::Global) -> i32 {
    if a.options.len() < 2 {
        eprintln!("error: at least two --option values are required");
        return code::USAGE;
    }
    if !a.probs.is_empty() && a.probs.len() != a.options.len() {
        eprintln!(
            "error: {} --prob values for {} --option values; give one per option or none",
            a.probs.len(),
            a.options.len()
        );
        return code::USAGE;
    }
    let options: Vec<(String, Option<u8>)> = a
        .options
        .iter()
        .enumerate()
        .map(|(i, label)| (label.clone(), a.probs.get(i).copied()))
        .collect();
    let draft = client::QuizDraft {
        title: a.title.clone(),
        description: a.description.clone(),
        options,
        closes_at: a.closes_at.clone(),
        image_url: a.image_url.clone(),
        news_url: a.news_url.clone(),
        note: a.note.clone(),
    };
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.create_quiz(&draft)
    };
    let detail = format!(
        "create quiz {:?} with {} options, closing {}",
        draft.title,
        draft.options.len(),
        draft.closes_at
    );
    money_action(
        settings,
        g,
        req,
        &format!("create quiz {:?}", draft.title),
        &detail,
    )
}

fn cmd_schedule(c: cli::ScheduleCmd, settings: &Settings, g: &cli::Global) -> i32 {
    match c {
        cli::ScheduleCmd::Add(a) => cmd_schedule_add(a, settings),
        cli::ScheduleCmd::List => cmd_schedule_list(settings, g),
        cli::ScheduleCmd::Remove(a) => cmd_schedule_remove(a, settings),
        cli::ScheduleCmd::Reconcile(a) => cmd_schedule_reconcile(a, settings, g),
        cli::ScheduleCmd::Run(a) => cmd_schedule_run(a, settings, g),
    }
}

fn cmd_schedule_add(a: cli::ScheduleAddArgs, settings: &Settings) -> i32 {
    if !(10..=100_000).contains(&a.stake) {
        eprintln!(
            "error: --stake must be between 10 and 100000 (the server refuses anything else)"
        );
        return code::USAGE;
    }
    let at = match schedule::parse_at(&a.at) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: --at: {}", e);
            return code::USAGE;
        }
    };
    let explicit_offset =
        a.at.split_once('T')
            .or_else(|| a.at.split_once(' '))
            .map(|(_, t)| t.contains('+') || t.contains('-') || t.contains('Z'))
            .unwrap_or(false);
    let at = if explicit_offset {
        at
    } else {
        match local_offset_minutes() {
            Some(off) => match schedule::normalise_with_offset(&a.at, off) {
                Ok(v) => v,
                Err(_) => at,
            },
            None => {
                eprintln!(
                    "error: --at has no UTC offset and this platform does not report one; write it explicitly (e.g. 2026-12-01T12:00+09:00)"
                );
                return code::USAGE;
            }
        }
    };

    let path = settings.schedule_path.clone();
    let mut q = match schedule::Schedule::load(&path) {
        Ok(q) => q,
        Err(e) => {
            eprintln!("error: {}", e);
            return code::FAILED;
        }
    };
    let id = q.new_id();
    q.entries.push(schedule::Entry {
        id: id.clone(),
        at: at.clone(),
        event: a.event.clone(),
        option: a.option.clone(),
        stake: a.stake,
        state: schedule::State::Pending,
        note: None,
        updated_at: None,
    });
    if let Err(e) = q.save(&path) {
        eprintln!("error: {}", e);
        return code::FAILED;
    }
    eprintln!(
        "queued {} at {} ({} coins on event {}",
        id, at, a.stake, a.event
    );
    let entry = q.entries.last().cloned();
    if let Some(e) = entry {
        emit_entry(&e);
    }
    code::OK
}

fn local_offset_minutes() -> Option<i32> {
    Some((local_utc_offset_seconds()? / 60) as i32)
}

#[cfg(windows)]
fn local_utc_offset_seconds() -> Option<i64> {
    None
}

#[cfg(not(windows))]
fn local_utc_offset_seconds() -> Option<i64> {
    let out = std::process::Command::new("date")
        .arg("+%z")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let text = text.trim();
    let (sign, rest) = match text.split_at(1) {
        ("+", r) => (1i64, r),
        ("-", r) => (-1i64, r),
        _ => return None,
    };
    if rest.len() != 4 {
        return None;
    }
    let hh: i64 = rest[..2].parse().ok()?;
    let mm: i64 = rest[2..].parse().ok()?;
    Some(sign * (hh * 3600 + mm * 60))
}

fn cmd_schedule_list(settings: &Settings, g: &cli::Global) -> i32 {
    let path = settings.schedule_path.clone();
    match schedule::Schedule::load(&path) {
        Ok(q) => {
            let body =
                serde_json::to_value(&q).unwrap_or_else(|_| serde_json::json!({"entries": []}));
            emit(g, &body);
            code::OK
        }
        Err(e) => {
            eprintln!("error: {}", e);
            code::FAILED
        }
    }
}

fn cmd_schedule_remove(a: cli::ScheduleRemoveArgs, settings: &Settings) -> i32 {
    let path = settings.schedule_path.clone();
    let mut q = match schedule::Schedule::load(&path) {
        Ok(q) => q,
        Err(e) => {
            eprintln!("error: {}", e);
            return code::FAILED;
        }
    };
    let before = q.entries.len();
    q.entries.retain(|e| e.id != a.id);
    if q.entries.len() == before {
        eprintln!("error: no entry with id {}", a.id);
        return code::FAILED;
    }
    match q.save(&path) {
        Ok(()) => {
            eprintln!("removed {}", a.id);
            code::OK
        }
        Err(e) => {
            eprintln!("error: {}", e);
            code::FAILED
        }
    }
}

fn cmd_schedule_run(a: cli::ScheduleRunArgs, settings: &Settings, g: &cli::Global) -> i32 {
    let path = settings.schedule_path.clone();
    let session = match load_session(settings) {
        Ok(s) => s,
        Err(c) => return c,
    };
    if !has_any_token(settings, g, &session) {
        eprintln!(
            "error: the queue needs a session. Run `sakiyomi auth import-token` or pass --token."
        );
        return code::AUTH;
    }
    let transport = make_transport(settings, g, &session);
    let started = std::time::Instant::now();

    loop {
        if a.max_seconds > 0 && started.elapsed().as_secs() >= a.max_seconds {
            eprintln!("stopping: --max-seconds elapsed");
            return code::OK;
        }
        let mut q = match schedule::Schedule::load(&path) {
            Ok(q) => q,
            Err(e) => {
                eprintln!("error: {}", e);
                return code::FAILED;
            }
        };
        let Some(due) = q.next_due().cloned() else {
            if a.once {
                eprintln!("nothing pending");
                return code::OK;
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
            continue;
        };

        let wait = seconds_until(&due.at);
        if wait > 0 {
            if a.once && a.max_seconds == 0 {
                eprintln!(
                    "next entry {} is due in {}s at {}; use `run` without --once, or wait",
                    due.id, wait, due.at
                );
                return code::OK;
            }
            let sleep = (wait.min(30) as u64).max(1);
            std::thread::sleep(std::time::Duration::from_secs(sleep));
            continue;
        }

        if let Some(e) = q.find_mut(&due.id) {
            e.state = schedule::State::InFlight;
            e.updated_at = Some(schedule::now_rfc3339());
            e.note = None;
        }
        if let Err(e) = q.save(&path) {
            eprintln!("error: could not mark {} in flight: {}", due.id, e);
            return code::FAILED;
        }

        let req = {
            let api = Api::new(settings.app_version.clone());
            api.buy(&due.event, &due.option, due.stake)
        };
        eprintln!(
            "sending {}: {} coins on event {} option {} (scheduled for {})",
            due.id, due.stake, due.event, due.option, due.at
        );
        let outcome =
            guard::MoneyGuard::new(&transport, req, format!("scheduled buy {}", due.id)).run();
        let (rc, msg) = outcome.report();
        let (state, note) = match rc {
            0 => (schedule::State::Done, shorten(&msg)),
            code::DECLINED => (
                schedule::State::Pending,
                "declined at the prompt".to_string(),
            ),
            code::NOT_SENT => (schedule::State::NotSent, shorten(&msg)),
            code::OUTCOME_UNKNOWN => (schedule::State::InFlight, shorten(&msg)),
            _ => (schedule::State::Rejected, shorten(&msg)),
        };
        println!("[{}] {}", due.id, msg);

        let mut fresh = match schedule::Schedule::load(&path) {
            Ok(q) => q,
            Err(e) => {
                eprintln!("error: {}", e);
                return code::FAILED;
            }
        };
        if let Some(e) = fresh.find_mut(&due.id) {
            e.state = state;
            e.note = Some(note);
            e.updated_at = Some(schedule::now_rfc3339());
        }
        if let Err(e) = fresh.save(&path) {
            eprintln!("error: could not record the outcome of {}: {}", due.id, e);
            return code::FAILED;
        }

        if rc != 0 && rc != code::DECLINED {
            eprintln!("entry {} ended as {:?} (exit {})", due.id, state, rc);
        }
        if a.once {
            return rc;
        }
    }
}

pub(crate) fn strip_video_from_report(msg: &str) -> String {
    let Some(body) = msg.strip_prefix("ok: ") else {
        return msg.to_string();
    };
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(body) else {
        return msg.to_string();
    };
    const VIDEO_KEYS: [&str; 5] = [
        "video",
        "video_received",
        "video_coins",
        "video_max",
        "daily_cap",
    ];
    if let Some(obj) = v.as_object_mut() {
        for key in VIDEO_KEYS {
            obj.remove(key);
        }
        if let Some(today) = obj.get_mut("today").and_then(|t| t.as_object_mut()) {
            today.remove("video_done");
            today.remove("next");
        }
    }
    format!("ok: {}", crate::output::to_json(&v))
}

fn no_payout_note(msg: &str) -> Option<String> {
    let body = msg.strip_prefix("ok: ")?;
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let cleared = v.get("cleared").and_then(|c| c.as_bool()).unwrap_or(false);
    let paid = v.get("reward").map(|r| !r.is_null()).unwrap_or(false);
    if !cleared || paid {
        return None;
    }
    let free_done = v
        .get("today")
        .and_then(|t| t.get("free_done"))
        .and_then(|f| f.as_bool())
        .unwrap_or(false);
    let coins = v
        .get("today")
        .and_then(|t| t.get("coins"))
        .and_then(|c| c.as_u64())
        .unwrap_or(0);
    let free_coins = v.get("free_coins").and_then(|c| c.as_u64()).unwrap_or(0);
    if free_done {
        Some(format!(
            "cleared, but today's free clear is already paid ({} coins today, {} per day). The next clear that pays is tomorrow (JST).",
            coins, free_coins
        ))
    } else {
        Some(format!(
            "cleared, but the server paid nothing this round (free_coins {} was not granted)",
            free_coins
        ))
    }
}

fn shorten(s: &str) -> String {
    s.replace('\n', " ")
}

fn seconds_until(at: &str) -> i64 {
    match schedule::unix_from_rfc(at) {
        Ok(t) => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            t - now
        }
        Err(_) => 0,
    }
}

fn cmd_schedule_reconcile(
    a: cli::ScheduleReconcileArgs,
    settings: &Settings,
    g: &cli::Global,
) -> i32 {
    if a.done == a.retry {
        eprintln!("error: pass exactly one of --done or --retry");
        return code::USAGE;
    }
    let path = settings.schedule_path.clone();
    let mut q = match schedule::Schedule::load(&path) {
        Ok(q) => q,
        Err(e) => {
            eprintln!("error: {}", e);
            return code::FAILED;
        }
    };
    let now = schedule::now_rfc3339();
    let Some(entry) = q.find_mut(&a.id) else {
        eprintln!("error: no entry with id {}", a.id);
        return code::FAILED;
    };
    entry.state = if a.done {
        schedule::State::Done
    } else {
        schedule::State::NotSent
    };
    entry.note = Some(if a.done {
        "settled by hand as done".to_string()
    } else {
        "settled by hand as retryable".to_string()
    });
    entry.updated_at = Some(now);
    match q.save(&path) {
        Ok(()) => {
            let body = serde_json::to_value(&q).unwrap_or_else(|_| serde_json::json!({}));
            emit(g, &body);
            code::OK
        }
        Err(e) => {
            eprintln!("error: {}", e);
            code::FAILED
        }
    }
}

fn emit_entry(e: &schedule::Entry) {
    let body = serde_json::to_value(e).unwrap_or_else(|_| serde_json::json!({}));
    println!("{}", output::to_json(&body));
}

fn money_action(
    settings: &Settings,
    g: &cli::Global,
    req: WireRequest,
    what: &str,
    detail: &str,
) -> i32 {
    let session = match load_session(settings) {
        Ok(s) => s,
        Err(c) => return c,
    };
    let transport = make_transport(settings, g, &session);

    if g.dry_run {
        print!(
            "{}",
            guard::describe(&req, transport.base(), session.token())
        );
        if session.token().is_none() {
            eprintln!("note: no session token; this request would be rejected with 401");
        }
        eprintln!("dry-run: nothing was sent");
        return code::OK;
    }

    if !has_any_token(settings, g, &session) {
        eprintln!(
            "error: this action needs a session. Run `sakiyomi auth import-token` or pass --token."
        );
        return code::AUTH;
    }

    if !g.yes && !ask(what, detail) {
        return code::DECLINED;
    }

    let outcome = guard::MoneyGuard::new(&transport, req, what).run();
    let (exit, msg) = outcome.report();
    if exit == code::OK {
        println!("{}", msg);
    } else {
        eprintln!("{}", msg);
    }
    exit
}

fn ask(what: &str, detail: &str) -> bool {
    let stdin = std::io::stdin();
    let interactive = stdin.is_terminal();
    let mut input = stdin.lock();
    let mut out = std::io::stderr();
    let shown = if interactive {
        detail.to_string()
    } else {
        format!(
            "{}\n(no terminal attached; pass --yes to proceed non-interactively)",
            detail
        )
    };
    match guard::confirm(what, &shown, &mut input, &mut out) {
        Ok(true) => true,
        Ok(false) => {
            eprintln!("aborted");
            false
        }
        Err(e) => {
            eprintln!("error reading confirmation: {}", e);
            false
        }
    }
}

fn cmd_buy(a: cli::BuyArgs, settings: &Settings, g: &cli::Global) -> i32 {
    if !(10..=100_000).contains(&a.stake) {
        eprintln!(
            "error: --stake must be between 10 and 100000 (the server refuses anything else)"
        );
        return code::USAGE;
    }
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.buy(&a.event, &a.option, a.stake)
    };
    if g.dry_run {
        let session = load_session(settings).unwrap_or_default();
        let transport = make_transport(settings, g, &session);
        let board_req = a.board_request(&Api::new(settings.app_version.clone()));
        print!(
            "{}",
            guard::describe(&req, transport.base(), session.token())
        );
        if session.token().is_none() {
            eprintln!("note: no session token; this request would be rejected with 401");
        }
        match transport.send(&board_req) {
            Ok(resp) if (200..300).contains(&resp.status) => match resp.body.get("event") {
                Some(event) => match estimate::buy_estimate(event, &a.option, a.stake) {
                    Some(e) => {
                        println!("estimate:");
                        println!("  buy_prob: {:.4}", e.buy_prob);
                        println!("  shares:   {}", e.shares);
                        println!("  weight:   {} / total {}", e.weight, e.total_weight);
                    }
                    None => eprintln!(
                        "warning: no estimate; option {} was not found on event {} or the board lacks weights",
                        a.option, a.event
                    ),
                },
                None => eprintln!("warning: no estimate; the event reply carried no 'event'"),
            },
            Ok(resp) => eprintln!(
                "warning: no estimate; GET /events/{} returned HTTP {}",
                a.event, resp.status
            ),
            Err(e) => eprintln!("warning: no estimate; {}", e),
        }
        eprintln!("dry-run: nothing was sent");
        return code::OK;
    }
    let detail = format!("{} x {} coins on event {}", a.option, a.stake, a.event);
    money_action(settings, g, req, &format!("buy into {}", a.event), &detail)
}

fn cmd_sell(a: cli::SellArgs, settings: &Settings, g: &cli::Global) -> i32 {
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.sell(&a.position)
    };
    money_action(
        settings,
        g,
        req,
        &format!("sell position {}", a.position),
        "the whole position is sold; the app sends no amount",
    )
}

fn cmd_claim(a: cli::ClaimArgs, settings: &Settings, g: &cli::Global) -> i32 {
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.claim(&a.mission)
    };
    money_action(
        settings,
        g,
        req,
        &format!("claim mission {}", a.mission),
        "claims the mission reward for this account",
    )
}

fn cmd_transfer(a: cli::TransferArgs, settings: &Settings, g: &cli::Global) -> i32 {
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.transfer(&a.to, a.amount, &a.message)
    };
    let detail = format!(
        "send {} points to {} (message: {:?})",
        a.amount, a.to, a.message
    );
    money_action(settings, g, req, &format!("transfer to {}", a.to), &detail)
}

fn cmd_invite_claim(a: cli::InviteClaimArgs, settings: &Settings, g: &cli::Global) -> i32 {
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.invite_claim(&a.code)
    };
    money_action(
        settings,
        g,
        req,
        &format!("claim invite code {}", a.code),
        "invite codes can usually be claimed only once per account",
    )
}

fn cmd_gift_exchange(a: cli::GiftExchangeArgs, settings: &Settings, g: &cli::Global) -> i32 {
    let items: serde_json::Value = match serde_json::from_str(&a.items) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: --items is not valid JSON: {}", e);
            return code::USAGE;
        }
    };
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.gifts_exchange(&a.batch, items)
    };
    let detail = format!("exchange batch {} with items {}", a.batch, a.items);
    money_action(
        settings,
        g,
        req,
        &format!("exchange gift batch {}", a.batch),
        &detail,
    )
}

fn cmd_btc1m(c: cli::Btc1mCmd, settings: &Settings, g: &cli::Global) -> i32 {
    match c {
        cli::Btc1mCmd::Status => read(settings, g, |api| api.btc1m()),
        cli::Btc1mCmd::Ranking(a) => read(settings, g, |api| api.btc1m_ranking(&a.period)),
        cli::Btc1mCmd::Lookup(a) => read(settings, g, |api| api.btc1m_by_request(&a.request_id)),
        cli::Btc1mCmd::Bet(a) => cmd_btc1m_bet(a, settings, g),
        cli::Btc1mCmd::Claim(a) => {
            if !matches!(a.currency.as_str(), "coin" | "point" | "trial_point") {
                eprintln!("error: --currency must be coin, point or trial_point");
                return code::USAGE;
            }
            let req = {
                let api = Api::new(settings.app_version.clone());
                api.btc1m_claim(&a.round, &a.currency)
            };
            money_action(
                settings,
                g,
                req,
                &format!("claim btc1m round {}", a.round),
                &format!("round {} in {}", a.round, a.currency),
            )
        }
    }
}

fn cmd_btc1m_bet(a: cli::Btc1mBetArgs, settings: &Settings, g: &cli::Global) -> i32 {
    if !matches!(a.dir.as_str(), "up" | "down") {
        eprintln!("error: --dir must be up or down");
        return code::USAGE;
    }
    let request_id = if a.request_id.is_empty() {
        let id = client::btc1m_request_id();
        if id.is_empty() {
            eprintln!("error: could not obtain random bytes for the request id");
            return code::FAILED;
        }
        id
    } else {
        a.request_id.clone()
    };

    let state_req = {
        let api = Api::new(settings.app_version.clone());
        api.btc1m()
    };
    let (rc, state) = perform_with(settings, g, &state_req, false);
    let stake_bounds = match (rc, &state) {
        (code::OK, Some(body)) => {
            let min = body.get("min_stake").and_then(|v| v.as_u64());
            let max = body.get("max_stake").and_then(|v| v.as_u64());
            (min, max)
        }
        _ => (None, None),
    };
    if let (Some(min), Some(max)) = stake_bounds {
        if !(min..=max).contains(&a.stake) {
            eprintln!(
                "error: --stake must be between {} and {} (the server reports those bounds)",
                min, max
            );
            return code::USAGE;
        }
    }
    let req = {
        let api = Api::new(settings.app_version.clone());
        api.btc1m_place(&a.dir, a.stake, &request_id)
    };
    let detail = format!(
        "{} {} coins on the next 1-minute BTC round (request {})",
        a.dir, a.stake, request_id
    );
    let rc = money_action(settings, g, req, "place a btc1m bet", &detail);
    if rc == code::OK && !g.dry_run {
        eprintln!(
            "note: the round settles about 60 seconds after acceptance. \
             `btc1m lookup {}` reports it, and `btc1m claim <round>` collects a win.",
            request_id
        );
    }
    rc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> serde_json::Value {
        serde_json::json!({
            "enabled": true,
            "reward_coins": 10,
            "daily_limit": 5,
            "used_today": 5,
            "remaining": 0,
            "unit_id": "ca-app-pub-example/example",
            "user_ref": "u000",
            "result": null,
            "win_bonus_coins": 10,
            "win_bonus": null,
            "login_bonus_coins": 30,
            "login_bonus": {"day": "2026-11-27", "available": true, "received": false},
            "minigame_bonus_coins": 10,
            "minigame_bonus": null
        })
    }

    #[test]
    fn the_ad_shaped_keys_are_removed() {
        let mut body = sample();
        strip_ad_fields(&mut body);
        let obj = body.as_object().unwrap();
        for gone in [
            "enabled",
            "reward_coins",
            "daily_limit",
            "used_today",
            "remaining",
            "unit_id",
            "user_ref",
            "result",
            "win_bonus",
            "win_bonus_coins",
            "minigame_bonus",
            "minigame_bonus_coins",
        ] {
            assert!(!obj.contains_key(gone), "{} should be gone", gone);
        }
    }

    #[test]
    fn the_login_bonus_survives() {
        let mut body = sample();
        strip_ad_fields(&mut body);
        let obj = body.as_object().unwrap();
        assert_eq!(obj["login_bonus_coins"], 30);
        assert_eq!(obj["login_bonus"]["available"], true);
        assert_eq!(obj.len(), 2, "only the login fields remain");
    }

    #[test]
    fn the_finish_report_loses_the_video_figures() {
        let raw = r#"ok: {"play_id": 1, "cleared": true, "reward": null, "video": {"coins": 10}, "video_received": false, "video_coins": 10, "video_max": 2, "daily_cap": 40, "free_coins": 20, "today": {"free_done": true, "video_done": 0, "coins": 20, "next": "video"}}"#;
        let out = strip_video_from_report(raw);
        let body: serde_json::Value =
            serde_json::from_str(out.strip_prefix("ok: ").unwrap()).unwrap();
        let obj = body.as_object().unwrap();
        for gone in [
            "video",
            "video_received",
            "video_coins",
            "video_max",
            "daily_cap",
        ] {
            assert!(!obj.contains_key(gone), "{} should be gone", gone);
        }
        let today = obj["today"].as_object().unwrap();
        assert!(!today.contains_key("video_done"));
        assert!(!today.contains_key("next"));
        assert_eq!(obj["free_coins"], 20);
        assert_eq!(today["coins"], 20);
        assert_eq!(today["free_done"], true);
    }

    #[test]
    fn a_failure_message_reaches_the_caller_intact() {
        let raw = "rejected by the server: ... -> HTTP 409";
        assert_eq!(strip_video_from_report(raw), raw);
        let broken = "ok: {not json";
        assert_eq!(strip_video_from_report(broken), broken);
    }

    #[test]
    fn the_symbol_table_matches_the_app() {
        assert_eq!(Api::updown_symbol_for("ビットコイン"), Some("btc"));
        assert_eq!(Api::updown_symbol_for("プロ野球"), None);
        assert_eq!(Api::updown_symbol_for(""), None);
    }

    #[test]
    fn stripping_a_non_object_is_a_no_op() {
        let mut body = serde_json::json!([1, 2]);
        strip_ad_fields(&mut body);
        assert_eq!(body, serde_json::json!([1, 2]));
    }
}
