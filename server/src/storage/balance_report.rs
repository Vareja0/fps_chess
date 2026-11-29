//! Tests of the **Balance report** script (plan balance-report): each of
//! `docs/balance/duel-report.sql`'s queries run against known duels.

use super::test_db::TestDb;
use shared::chess::PieceKind;
use shared::weapons::{stats, weapon_for};
use sqlx::Row;

const SCRIPT: &str = include_str!("../../../docs/balance/duel-report.sql");

/// The script's sections in order: `(name, statement)`, split on the
/// `-- report: <name>` markers, then stripped of `--` comments (D8).
fn sections() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in SCRIPT.lines() {
        if let Some(name) = line.strip_prefix("-- report: ") {
            out.push((name.trim().to_string(), String::new()));
        } else if let Some((_, sql)) = out.last_mut() {
            let code = line.split("--").next().unwrap_or("");
            sql.push_str(code);
            sql.push('\n');
        }
    }
    out
}

fn section(name: &str) -> String {
    sections()
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("section {name}"))
        .1
}

/// Every row of a section, each column as text (the script casts them).
async fn run(db: &TestDb, name: &str) -> Vec<Vec<Option<String>>> {
    sqlx::query(&section(name))
        .fetch_all(&db.pool)
        .await
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .iter()
        .map(|row| {
            (0..row.len())
                .map(|i| row.try_get::<Option<String>, _>(i).expect("text column"))
                .collect()
        })
        .collect()
}

fn row(cells: &[Option<&str>]) -> Vec<Option<String>> {
    cells.iter().map(|c| c.map(str::to_string)).collect()
}

/// One recorded duel of the fixture.
struct Duel {
    attacker: &'static str,
    defender: &'static str,
    attacker_color: &'static str,
    winner: &'static str,
    reason: &'static str,
    duration_ms: i32,
    arena: &'static str,
    /// Attacker's then defender's shots and hits.
    shots: [i32; 2],
    hits: [i32; 2],
    promotion: Option<&'static str>,
}

const fn duel(
    attacker: &'static str,
    defender: &'static str,
    winner: &'static str,
    reason: &'static str,
) -> Duel {
    Duel {
        attacker,
        defender,
        attacker_color: "white",
        winner,
        reason,
        duration_ms: 10_000,
        arena: "crucible",
        shots: [0, 0],
        hits: [0, 0],
        promotion: None,
    }
}

/// A fresh database holding one match with `duels` (or `None`: skip).
async fn with_duels(duels: &[Duel]) -> Option<TestDb> {
    let db = TestDb::fresh().await?;
    let id = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO matches (id, white_name, black_name, winner, reason, started_at, finished_at) \
         VALUES ($1, 'a', 'b', 'white', 'checkmate', now(), now())",
    )
    .bind(id)
    .execute(&db.pool)
    .await
    .unwrap();
    for (seq, d) in duels.iter().enumerate() {
        sqlx::query(
            "INSERT INTO duels (match_id, seq, from_file, from_rank, to_file, to_rank, promotion, \
             arena, attacker_color, attacker_piece, defender_piece, winner, reason, duration_ms, \
             attacker_health, defender_health, attacker_shots, defender_shots, attacker_hits, \
             defender_hits) \
             VALUES ($1, $2, 0, 0, 0, 0, $3, $4, $5, $6, $7, $8, $9, $10, 0, 0, $11, $12, $13, $14)",
        )
        .bind(id)
        .bind(i16::try_from(seq + 1).unwrap())
        .bind(d.promotion)
        .bind(d.arena)
        .bind(d.attacker_color)
        .bind(d.attacker)
        .bind(d.defender)
        .bind(d.winner)
        .bind(d.reason)
        .bind(d.duration_ms)
        .bind(d.shots[0])
        .bind(d.shots[1])
        .bind(d.hits[0])
        .bind(d.hits[1])
        .execute(&db.pool)
        .await
        .unwrap();
    }
    Some(db)
}

/// `n` copies of a duel.
fn times(n: usize, d: impl Fn() -> Duel) -> Vec<Duel> {
    (0..n).map(|_| d()).collect()
}

/// R1: per unordered piece pair, the better piece's win rate against its band.
#[tokio::test]
async fn pg_report_pairings() {
    let mut duels = vec![
        // Pawn vs queen: the queen wins both eliminations, the pawn the timeout.
        duel("pawn", "queen", "defender", "eliminated"),
        duel("queen", "pawn", "attacker", "eliminated"),
        duel("pawn", "queen", "attacker", "timeout"),
        duel("pawn", "queen", "attacker", "abandoned"),
        // A promoting capture counts as the pawn that moved.
        Duel {
            promotion: Some("queen"),
            ..duel("pawn", "knight", "attacker", "eliminated")
        },
        // Rook vs rook: one win each way.
        duel("rook", "rook", "attacker", "eliminated"),
        duel("rook", "rook", "defender", "eliminated"),
    ];
    // Rook vs bishop: the rook wins 18 of 30.
    duels.extend(times(9, || {
        duel("rook", "bishop", "attacker", "eliminated")
    }));
    duels.extend(times(9, || {
        duel("bishop", "rook", "defender", "eliminated")
    }));
    duels.extend(times(12, || {
        duel("bishop", "rook", "attacker", "eliminated")
    }));
    // Knight vs bishop: the bishop wins 21 of 30.
    duels.extend(times(21, || {
        duel("knight", "bishop", "defender", "eliminated")
    }));
    duels.extend(times(9, || {
        duel("knight", "bishop", "attacker", "eliminated")
    }));
    let Some(db) = with_duels(&duels).await else {
        return;
    };
    let s = Some;
    assert_eq!(
        run(&db, "pairings").await,
        vec![
            row(&[
                s("queen"),
                s("pawn"),
                s("3"),
                s("3"),
                s("2"),
                s("66.7"),
                s("1"),
                s("100.0"),
                s("50.0"),
                s("75-85"),
                s("low sample")
            ]),
            row(&[
                s("rook"),
                s("bishop"),
                s("1"),
                s("30"),
                s("18"),
                s("60.0"),
                s("9"),
                s("100.0"),
                s("42.9"),
                s("55-65"),
                s("in band")
            ]),
            row(&[
                s("rook"),
                s("rook"),
                s("0"),
                s("2"),
                s("1"),
                s("50.0"),
                s("2"),
                None,
                None,
                s("45-55"),
                s("low sample")
            ]),
            row(&[
                s("bishop"),
                s("knight"),
                s("0"),
                s("30"),
                s("21"),
                s("70.0"),
                s("0"),
                None,
                s("70.0"),
                s("45-55"),
                s("out of band")
            ]),
            row(&[
                s("knight"),
                s("pawn"),
                s("1"),
                s("1"),
                s("0"),
                s("0.0"),
                s("0"),
                None,
                s("0.0"),
                s("55-65"),
                s("low sample")
            ]),
        ]
    );
    db.close().await;
}

/// The piece table at the head of a query: `(piece, tier, weapon)` rows.
fn piece_tables() -> Vec<Vec<(String, u8, String)>> {
    let mut tables = Vec::new();
    for (_, sql) in sections() {
        let Some(start) = sql.find("piece (piece, tier, weapon) AS (VALUES") else {
            continue;
        };
        let rest = &sql[start..];
        let body = &rest[rest.find("VALUES").unwrap() + 6..rest.find("))").unwrap() + 1];
        let rows = body
            .split("),")
            .map(|r| {
                let cells: Vec<&str> = r
                    .trim()
                    .trim_matches(|c| c == '(' || c == ')')
                    .split(',')
                    .map(|c| c.trim().trim_matches('\''))
                    .collect();
                (
                    cells[0].to_string(),
                    cells[1].parse().unwrap(),
                    cells[2].to_string(),
                )
            })
            .collect();
        tables.push(rows);
    }
    tables
}

/// R9: every piece table in the script matches `shared::weapons`.
#[test]
fn report_piece_tables_match_the_weapons() {
    let expected: Vec<(String, u8, String)> = [
        ("pawn", PieceKind::Pawn),
        ("knight", PieceKind::Knight),
        ("bishop", PieceKind::Bishop),
        ("rook", PieceKind::Rook),
        ("king", PieceKind::King),
        ("queen", PieceKind::Queen),
    ]
    .into_iter()
    .map(|(name, kind)| {
        let weapon = weapon_for(kind);
        let wire = serde_json::to_value(weapon).unwrap();
        (
            name.to_string(),
            stats(weapon).tier,
            wire.as_str().unwrap().to_string(),
        )
    })
    .collect();
    let tables = piece_tables();
    assert_eq!(
        tables.len(),
        3,
        "pairings, pieces and weapons each carry the table"
    );
    for table in tables {
        assert_eq!(table, expected);
    }
}

/// R7: the script holds only the marked, read-only sections, in order.
#[test]
fn report_script_is_read_only_sections() {
    let names: Vec<String> = sections().into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        [
            "pairings",
            "pieces",
            "weapons",
            "fight_time",
            "timeouts",
            "arena_sides"
        ]
    );
    assert!(SCRIPT.lines().all(|l| !l.trim_start().starts_with('\\')));
    for (name, sql) in sections() {
        let statements: Vec<&str> = sql
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        assert_eq!(statements.len(), 1, "{name}: one statement");
        let head = statements[0].to_uppercase();
        assert!(
            head.starts_with("SELECT") || head.starts_with("WITH"),
            "{name}"
        );
        let words: Vec<&str> = head
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .collect();
        for write in [
            "INSERT", "UPDATE", "DELETE", "DROP", "ALTER", "TRUNCATE", "CREATE", "GRANT",
        ] {
            assert!(!words.contains(&write), "{name}: {write}");
        }
    }
}

/// Shots and hits on a fixture duel: attacker's then defender's.
fn fired(d: Duel, shots: [i32; 2], hits: [i32; 2]) -> Duel {
    Duel { shots, hits, ..d }
}

/// A small mixed fixture for the per-piece and per-weapon sections.
fn mixed() -> Vec<Duel> {
    vec![
        fired(
            duel("pawn", "queen", "defender", "eliminated"),
            [10, 20],
            [2, 10],
        ),
        fired(
            duel("queen", "pawn", "defender", "timeout"),
            [30, 8],
            [12, 4],
        ),
        fired(
            duel("rook", "king", "attacker", "eliminated"),
            [25, 25],
            [10, 8],
        ),
        fired(
            duel("king", "rook", "attacker", "abandoned"),
            [100, 100],
            [50, 50],
        ),
        fired(
            duel("knight", "bishop", "attacker", "eliminated"),
            [16, 40],
            [8, 12],
        ),
    ]
}

/// R2: per piece, as either side; a piece that never fought is absent.
#[tokio::test]
async fn pg_report_pieces() {
    let Some(db) = with_duels(&mixed()).await else {
        return;
    };
    let s = Some;
    assert_eq!(
        run(&db, "pieces").await,
        vec![
            row(&[s("pawn"), s("2"), s("1"), s("50.0"), s("0.0"), s("100.0")]),
            row(&[s("bishop"), s("1"), s("0"), s("0.0"), None, s("0.0")]),
            row(&[s("knight"), s("1"), s("1"), s("100.0"), s("100.0"), None]),
            row(&[s("king"), s("1"), s("0"), s("0.0"), None, s("0.0")]),
            row(&[s("rook"), s("1"), s("1"), s("100.0"), s("100.0"), None]),
            row(&[s("queen"), s("2"), s("1"), s("50.0"), s("0.0"), s("100.0")]),
        ]
    );
    db.close().await;
}

/// R3: accuracy per weapon, rook and king pooled; abandoned duels and
/// weapons that never fired are left out.
#[tokio::test]
async fn pg_report_weapons() {
    let Some(db) = with_duels(&mixed()).await else {
        return;
    };
    let s = Some;
    assert_eq!(
        run(&db, "weapons").await,
        vec![
            row(&[s("pistol"), s("18"), s("6"), s("33.3")]),
            row(&[s("shotgun"), s("16"), s("8"), s("50.0")]),
            row(&[s("smg"), s("40"), s("12"), s("30.0")]),
            row(&[s("assault_rifle"), s("50"), s("18"), s("36.0")]),
            row(&[s("heavy"), s("50"), s("22"), s("44.0")]),
        ]
    );
    db.close().await;
    let Some(db) = with_duels(&[fired(
        duel("pawn", "rook", "attacker", "eliminated"),
        [5, 0],
        [1, 0],
    )])
    .await
    else {
        return;
    };
    assert_eq!(
        run(&db, "weapons").await,
        vec![row(&[s("pistol"), s("5"), s("1"), s("20.0")])]
    );
    db.close().await;
}

fn lasting(d: Duel, duration_ms: i32) -> Duel {
    Duel { duration_ms, ..d }
}

/// Four eliminations, a timeout and an abandoned duel.
fn timed() -> Vec<Duel> {
    vec![
        lasting(duel("pawn", "pawn", "attacker", "eliminated"), 10_000),
        lasting(duel("pawn", "pawn", "attacker", "eliminated"), 20_000),
        lasting(duel("pawn", "pawn", "attacker", "eliminated"), 20_001),
        lasting(duel("pawn", "pawn", "attacker", "eliminated"), 45_000),
        lasting(duel("pawn", "pawn", "attacker", "timeout"), 60_000),
        lasting(duel("pawn", "pawn", "attacker", "abandoned"), 5_000),
    ]
}

/// R4: average and median length of the eliminations only, whole ms.
#[tokio::test]
async fn pg_report_fight_time() {
    let Some(db) = with_duels(&timed()).await else {
        return;
    };
    let s = Some;
    assert_eq!(
        run(&db, "fight_time").await,
        vec![row(&[s("4"), s("23750"), s("20001")])]
    );
    db.close().await;
}

/// R5: timeouts over counted duels (abandoned left out); `high` from 10%.
#[tokio::test]
async fn pg_report_timeouts() {
    let s = Some;
    let Some(db) = with_duels(&timed()).await else {
        return;
    };
    assert_eq!(
        run(&db, "timeouts").await,
        vec![row(&[s("5"), s("1"), s("20.0"), s("high")])]
    );
    db.close().await;
    // At 10% exactly: high; under it (even when it shows as 10.0): ok.
    for (eliminations, timeouts, pct, verdict) in [
        (9, 1, "10.0", "high"),
        (10, 1, "9.1", "ok"),
        (181, 20, "10.0", "ok"),
    ] {
        let mut duels = times(eliminations, || {
            duel("pawn", "pawn", "attacker", "eliminated")
        });
        duels.extend(times(timeouts, || {
            duel("pawn", "pawn", "attacker", "timeout")
        }));
        let Some(db) = with_duels(&duels).await else {
            return;
        };
        let counted = (eliminations + timeouts).to_string();
        let timeouts = timeouts.to_string();
        assert_eq!(
            run(&db, "timeouts").await,
            vec![row(&[
                Some(counted.as_str()),
                Some(timeouts.as_str()),
                s(pct),
                s(verdict)
            ])]
        );
        db.close().await;
    }
}

fn at(d: Duel, arena: &'static str, attacker_color: &'static str) -> Duel {
    Duel {
        arena,
        attacker_color,
        ..d
    }
}

/// R6: per arena (retired ones too), the duelist at White's spawn's win rate.
#[tokio::test]
async fn pg_report_arena_sides() {
    let duels = [
        at(
            duel("pawn", "pawn", "attacker", "eliminated"),
            "crucible",
            "white",
        ),
        at(
            duel("pawn", "pawn", "attacker", "eliminated"),
            "crucible",
            "black",
        ),
        at(
            duel("pawn", "pawn", "defender", "timeout"),
            "crucible",
            "black",
        ),
        at(
            duel("pawn", "pawn", "defender", "eliminated"),
            "crypt",
            "white",
        ),
        at(
            duel("pawn", "pawn", "attacker", "abandoned"),
            "monolith",
            "white",
        ),
    ];
    let Some(db) = with_duels(&duels).await else {
        return;
    };
    let s = Some;
    assert_eq!(
        run(&db, "arena_sides").await,
        vec![
            row(&[s("crucible"), s("3"), s("2"), s("66.7")]),
            row(&[s("crypt"), s("1"), s("0"), s("0.0")]),
        ]
    );
    db.close().await;
}

/// R8: with no duels on record every section runs; the one-row sections
/// give zero counts and NULLs.
#[tokio::test]
async fn pg_report_on_no_duels() {
    let Some(db) = with_duels(&[]).await else {
        return;
    };
    let s = Some;
    for name in ["pairings", "pieces", "weapons", "arena_sides"] {
        assert_eq!(
            run(&db, name).await,
            Vec::<Vec<Option<String>>>::new(),
            "{name}"
        );
    }
    assert_eq!(
        run(&db, "fight_time").await,
        vec![row(&[s("0"), None, None])]
    );
    assert_eq!(
        run(&db, "timeouts").await,
        vec![row(&[s("0"), s("0"), None, None])]
    );
    db.close().await;
}

/// R1 at the verdict bounds: 29 duels are a low sample, a rate on a band's
/// bound is in band, one just under it is out even when it shows rounded
/// onto the bound; rook vs king (same tier) puts the king first.
#[tokio::test]
async fn pg_report_pairing_verdict_bounds() {
    let mut duels = Vec::new();
    // Knight vs pawn: 22 of 40, 55.0% exactly.
    duels.extend(times(22, || {
        duel("knight", "pawn", "attacker", "eliminated")
    }));
    duels.extend(times(18, || {
        duel("knight", "pawn", "defender", "eliminated")
    }));
    // Bishop vs pawn: 29 duels, all won: still a low sample.
    duels.extend(times(29, || {
        duel("bishop", "pawn", "attacker", "eliminated")
    }));
    // Rook vs pawn: 1299 of 2000, 64.95%: shows 65.0 but is under the band.
    duels.extend(times(1299, || {
        duel("rook", "pawn", "attacker", "eliminated")
    }));
    duels.extend(times(701, || {
        duel("rook", "pawn", "defender", "eliminated")
    }));
    // Rook vs king: the king attacks and wins.
    duels.push(duel("king", "rook", "attacker", "eliminated"));
    let Some(db) = with_duels(&duels).await else {
        return;
    };
    let verdicts: Vec<Vec<Option<String>>> = run(&db, "pairings")
        .await
        .into_iter()
        .map(|r| vec![r[0].clone(), r[1].clone(), r[5].clone(), r[10].clone()])
        .collect();
    let s = Some;
    assert_eq!(
        verdicts,
        vec![
            row(&[s("king"), s("rook"), s("100.0"), s("low sample")]),
            row(&[s("rook"), s("pawn"), s("65.0"), s("out of band")]),
            row(&[s("bishop"), s("pawn"), s("100.0"), s("low sample")]),
            row(&[s("knight"), s("pawn"), s("55.0"), s("in band")]),
        ]
    );
    db.close().await;
}
