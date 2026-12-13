//! Reward brackets for a board of 100 players (the player and 99 bots), shared
//! by Solo 1v1, the League of Victory (Arena 4v4) and the League of Honor.
//!
//! The archived reward tables grade tens of thousands of players, so everybody
//! on a 100-player board sat in the same few rows. The tables stay as they are:
//! a rank of 1-100 is paid the row of its bracket's source rank. The brackets are
//! the seven tiers the client shows, Master down to Bronze. Ranks past 100
//! (a server with more players) keep their own rows.
//!
//! `SprkRank100` in the client shows the same brackets from the same rows;
//! `client_shows_the_same_brackets` keeps the two lists equal.

/// (first rank, last rank, source rank in `MatchReward`, source rank in `HonorTierReward`)
pub(crate) const BRACKETS: [(i64, i64, i64, i64); 7] = [
    (1, 1, 1, 1),
    (2, 5, 2, 2),
    (6, 10, 6, 6),
    (11, 25, 11, 11),
    (26, 50, 31, 26),
    (51, 75, 101, 51),
    (76, 100, 201, 76),
];

fn bracket(rank: i64) -> Option<&'static (i64, i64, i64, i64)> {
    BRACKETS.iter().find(|b| rank >= b.0 && rank <= b.1)
}
/// The `MatchReward` rank a one-based final rank is paid as (Victory and Solo).
pub(crate) fn victory(rank: i64) -> i64 {
    bracket(rank).map_or(rank, |b| b.2)
}
/// The `HonorTierReward` (and season booster) rank a one-based final rank is paid as.
pub(crate) fn honor(rank: i64) -> i64 {
    bracket(rank).map_or(rank, |b| b.3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::community::tests::setup;
    use crate::api::inventory::item::n;

    #[test]
    fn brackets_cover_one_to_a_hundred_once() {
        let mut next = 1;
        for (min, max, _, _) in BRACKETS {
            assert_eq!(min, next);
            assert!(max >= min);
            next = max + 1;
        }
        assert_eq!(next, 101);
        assert_eq!((victory(3), victory(30), victory(75), victory(76), victory(100), victory(250)), (2, 31, 101, 201, 201, 250));
        assert_eq!((honor(5), honor(60), honor(75), honor(100), honor(101)), (2, 51, 51, 76, 101));
    }

    #[tokio::test]
    async fn a_better_bracket_always_pays_more() {
        let s = setup().await;
        let row = |table: &str, rank: i64| s.tables.arena_guild.rows(table).iter()
            .find(|v| rank >= n(v, "MinRank") && rank <= n(v, "MaxRank")).unwrap().clone();
        let victory: Vec<_> = BRACKETS.iter().map(|b| row("MatchReward", b.2)).collect();
        assert_eq!(victory.iter().map(|r| n(r, "SeasonReward")).collect::<Vec<_>>(), [10000, 7000, 5000, 4000, 3000, 2000, 1800]);
        assert_eq!(victory.iter().map(|r| n(r, "DailyReward")).collect::<Vec<_>>(), [6000, 5000, 3500, 3300, 3000, 2800, 2600]);
        let honor: Vec<_> = BRACKETS.iter().map(|b| row("HonorTierReward", b.3)).collect();
        assert_eq!(honor.iter().map(|r| n(r, "SeasonReward")).collect::<Vec<_>>(), [15000, 14500, 13500, 13000, 12500, 12000, 11500]);
    }

    #[test]
    fn client_shows_the_same_brackets() {
        let source = include_str!("../../../../client/managed/Assembly-CSharp/SprkRank100.cs");
        let list: String = BRACKETS.iter().map(|b| format!("new Bracket({}, {}, {}, {}),", b.0, b.1, b.2, b.3)).collect();
        let flat: String = source.split_whitespace().collect::<Vec<_>>().join(" ").replace("), new", "),new");
        assert!(flat.contains(list.trim_end_matches(',')), "SprkRank100.cs must list {list}");
    }
}
