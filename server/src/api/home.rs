//! SPRK Nhà room: the Hero at home and the friendship with each Hero.
//!
//! `/sprk/home/get` returns the room (Hero, friendship, today's turns), `save`
//! changes the Hero, `greet`, `talk` and `gift` are the three red buttons. They
//! act on the Hero at home; every limit, point, gold and item check is made here.
//! `gift` takes `Kind` ("Gold", the default, or "Potion" for the Lọ hồng hảo cảm
//! of the bag) and `Count`. A Hero with full points takes no gift, wife or not,
//! and what a gift gives past the maximum is lost.
//!
//! Records are `extension_state` kind `sprk_home` (no schema change): idx 0 =
//! `{"HeroIndex": n}`, idx = a Hero's index = `{"Point", "Day", "Greeted",
//! "Talks", "Gifts"}`. The last three are that `Day`'s and count as zero on any
//! other day. `wedding.rs` adds `Fiancee` to the first and `Married` and
//! `MarriedDay` to a wife's, and `Bond` (Điểm tình nghĩa) once she earns past the maximum. The day is the game clock's, so it changes at 00:00 in Vietnam
//! where `utc_offset_hours` is 7 (the offline game).
use crate::api::{inventory::item::n, system::request::Request};
use crate::database::DbConn;
use crate::error::{Result, ServerError};
use crate::state::AppState;
use axum::{body::Bytes, extract::State, Json};
use serde_json::{json, Value};
use std::sync::OnceLock;

pub(super) const KIND: &str = "sprk_home";
pub(super) const MAX_POINT: i64 = 10_000;
const GREET_POINT: i64 = 10;
/// A question's first choice is the one the Hero likes.
const TALK_POINTS: [i64; 2] = [10, 5];
const TALKS_PER_DAY: i64 = 5;
const QUESTIONS: i64 = 16;
const GIFT_POINT: i64 = 50;
const GIFT_GOLD: i64 = 60_000;
const GIFTS_PER_DAY: i64 = 3;
/// Lọ hồng hảo cảm (SPRK_HEART_POTION), sold in the Shop.
pub(crate) const HEART_POTION: i32 = 43094;
const POTION_POINT: i64 = 1_000;

/// Level n is reached at LEVELS[n - 1].0 points; the last one also needs a wedding.
const LEVELS: [(i64, &str); 20] = [
    (100, "Người lạ"),
    (250, "Người quen"),
    (450, "Bạn xã giao"),
    (650, "Bạn bè"),
    (900, "Cảm nắng"),
    (1250, "Crush đơn phương"),
    (1600, "Người trong mộng"),
    (2000, "Em gái mưa"),
    (2400, "Bạn thân khác giới"),
    (2900, "Trên tình bạn dưới tình yêu"),
    (3400, "Người đặc biệt"),
    (4000, "Người đang tìm hiểu"),
    (4600, "Mối quan hệ mập mờ"),
    (5200, "Người thương"),
    (5900, "Người yêu thử"),
    (6650, "Người yêu chính thức"),
    (7400, "Người yêu lâu năm"),
    (8250, "Bạn đời tương lai"),
    (9100, "Vị hôn thê"),
    (MAX_POINT, "Vợ"),
];

/// 0 below the first level.
fn level(point: i64, married: bool) -> usize {
    let reached = LEVELS.iter().filter(|l| point >= l.0).count();
    if married { reached } else { reached.min(LEVELS.len() - 1) }
}

/// The Heroes who may live here: women who are adults. `HomeHeroes.json` is the
/// client's HeroProfileTable (gender, age, height in cm; age 0 = not told). The
/// friendship is a courtship that ends in marriage, so Heroes under 18 stay out,
/// and so do those of a child's height whatever age their legend gives them.
fn may_live_here(hero: i64) -> bool {
    allowed().contains(&hero)
}

pub(crate) fn allowed() -> &'static [i64] {
    static ALLOWED: OnceLock<Vec<i64>> = OnceLock::new();
    ALLOWED.get_or_init(|| {
        let heroes: Vec<Value> = serde_json::from_str(include_str!("../../tables/HomeHeroes.json")).expect("HomeHeroes.json");
        heroes.iter()
            .filter(|h| h["Gender"] == "FEMALE" && (n(h, "Age") == 0 || n(h, "Age") >= 18) && n(h, "Height") >= 155)
            .map(|h| n(h, "HeroIndex"))
            .collect()
    })
}

/// The account's Heroes who may live here, in the order the room lists them.
pub(super) async fn residents(db: &mut DbConn, a: i64) -> Result<Vec<i64>> {
    let owned: Vec<i64> = crate::db::query_scalar("SELECT hero_index FROM heroes WHERE account_id=$1 ORDER BY star DESC,level DESC,hero_index")
        .bind(a).fetch_all(db).await?;
    Ok(owned.into_iter().filter(|h| may_live_here(*h)).collect())
}

pub(super) fn today() -> i64 {
    crate::clock::now().timestamp().div_euclid(86400)
}

pub(super) struct Friendship {
    hero: i64,
    pub(super) state: Value,
}

impl Friendship {
    pub(super) async fn load(db: &mut DbConn, a: i64, hero: i64, day: i64) -> Result<Self> {
        let mut state = crate::api::extensions::get(db, a, KIND, hero).await?;
        if !state.is_object() {
            state = json!({"Point": 0});
        }
        if n(&state, "Day") != day {
            state["Day"] = json!(day);
            state["Greeted"] = json!(false);
            state["Talks"] = json!(0);
            state["Gifts"] = json!(0);
        }
        Ok(Self { hero, state })
    }
    pub(super) async fn save(&self, db: &mut DbConn, a: i64) -> Result<()> {
        crate::api::extensions::put(db, a, KIND, self.hero, &self.state).await
    }
    pub(super) fn point(&self) -> i64 {
        n(&self.state, "Point")
    }
    fn greeted(&self) -> bool {
        self.state["Greeted"] == true
    }
    fn talks_left(&self) -> i64 {
        (TALKS_PER_DAY - n(&self.state, "Talks")).max(0)
    }
    fn gifts_left(&self) -> i64 {
        (GIFTS_PER_DAY - n(&self.state, "Gifts")).max(0)
    }
    pub(super) fn married(&self) -> bool {
        self.state["Married"] == true
    }
    fn level(&self) -> usize {
        level(self.point(), self.married())
    }
    /// "Lv.19 — Vị hôn thê"
    pub(super) fn level_text(&self) -> String {
        match self.level() {
            0 => "Lv.0".into(),
            l => format!("Lv.{l} — {}", LEVELS[l - 1].1),
        }
    }
    /// The wife's Điểm tình nghĩa: what she earned past MAX_POINT, spent on
    /// raising the ring she gave (wedding.rs). Spending it never lowers `Point`,
    /// so the title stays "Vợ".
    pub(super) fn bond(&self) -> i64 {
        n(&self.state, "Bond")
    }
    pub(super) fn set_bond(&mut self, bond: i64) {
        self.state["Bond"] = json!(bond.max(0));
    }
    /// Returns what was really added: the points stop at the maximum, and a
    /// wife's go on into her Điểm tình nghĩa.
    fn add(&mut self, points: i64) -> i64 {
        let before = self.point();
        let after = (before + points).min(MAX_POINT).max(before);
        self.state["Point"] = json!(after);
        let over = (before + points - after).max(0);
        if self.married() && over > 0 {
            self.set_bond(self.bond() + over);
            return after - before + over;
        }
        after - before
    }
}

/// The Hero at home. One who may not live here (or none) gives way to the first
/// Hero who may, and that is saved. 0: the account has no such Hero.
async fn at_home(db: &mut DbConn, a: i64, residents: &[i64]) -> Result<i64> {
    let saved = n(&crate::api::extensions::get(&mut *db, a, KIND, 0).await?, "HeroIndex");
    if residents.contains(&saved) {
        return Ok(saved);
    }
    let Some(&first) = residents.first() else { return Ok(0) };
    store(db, a, first, residents).await?;
    Ok(first)
}

async fn store(db: &mut DbConn, a: i64, hero: i64, residents: &[i64]) -> Result<()> {
    if !residents.contains(&hero) {
        return Err(ServerError::InvalidRequest("HeroNotAllowedAtHome".into()));
    }
    let mut state = crate::api::extensions::get(&mut *db, a, KIND, 0).await?;
    if !state.is_object() {
        state = json!({});
    }
    state["HeroIndex"] = json!(hero);
    crate::api::extensions::put(db, a, KIND, 0, &state).await
}

async fn view(db: &mut DbConn, a: i64, day: i64) -> Result<Value> {
    let residents = residents(&mut *db, a).await?;
    let hero = at_home(&mut *db, a, &residents).await?;
    let mut out = json!({"BaseResult": "Success", "Result": "Success", "SprkHome": 1, "HeroIndex": hero, "Heroes": residents,
        "Added": 0, "LevelUp": false, "Reason": ""});
    if hero > 0 {
        show(&mut out, &Friendship::load(&mut *db, a, hero, day).await?);
    }
    out["Potions"] = json!(potions(db, a).await?);
    out["PotionPoint"] = json!(POTION_POINT);
    Ok(out)
}

/// The heart potions that may be given (a locked stack may not).
async fn potions(db: &mut DbConn, a: i64) -> Result<i64> {
    Ok(crate::db::query_scalar("SELECT COALESCE(SUM(count),0) FROM items WHERE account_id=$1 AND item_index=$2 AND locked=0")
        .bind(a).bind(HEART_POTION).fetch_one(db).await?)
}

fn show(out: &mut Value, f: &Friendship) {
    let level = f.level();
    out["Point"] = json!(f.point());
    out["MaxPoint"] = json!(MAX_POINT);
    out["Level"] = json!(level);
    out["Title"] = json!(if level > 0 { LEVELS[level - 1].1 } else { "" });
    out["Greeted"] = json!(f.greeted());
    out["TalksLeft"] = json!(f.talks_left());
    out["GiftsLeft"] = json!(f.gifts_left());
    out["GiftsPerDay"] = json!(GIFTS_PER_DAY);
    out["GiftGold"] = json!(GIFT_GOLD);
    out["GiftPoint"] = json!(GIFT_POINT);
    out["Married"] = json!(f.married());
    out["Bond"] = json!(f.bond());
}

enum Action {
    Greet,
    /// The choice, 0 being the one the Hero likes.
    Talk(usize),
    /// Gifts of gold, each one of today's turns.
    Gift(i64),
    /// Heart potions from the bag, with no daily limit.
    Potion(i64),
}

/// How many gifts of `points` each fill the Hero's points (the last may give
/// more than is missing).
fn gifts_to_fill(f: &Friendship, points: i64) -> i64 {
    (MAX_POINT - f.point() + points - 1).max(0) / points
}

/// A refusal (no turns left, not enough gold) is a normal reply: `Added` 0 and
/// a `Reason`, with nothing taken.
async fn act(db: &mut DbConn, a: i64, action: Action, day: i64) -> Result<Value> {
    let mut out = view(&mut *db, a, day).await?;
    let hero = n(&out, "HeroIndex");
    if hero == 0 {
        return Err(ServerError::InvalidRequest("NobodyAtHome".into()));
    }
    let mut f = Friendship::load(&mut *db, a, hero, day).await?;
    let before = f.level();
    let mut reason = "";
    let mut added = 0;
    match action {
        Action::Greet if f.greeted() => reason = "Greeted",
        Action::Greet => {
            f.state["Greeted"] = json!(true);
            added = f.add(GREET_POINT);
        }
        Action::Talk(_) if f.talks_left() == 0 => reason = "NoTalks",
        Action::Talk(choice) => {
            f.state["Talks"] = json!(n(&f.state, "Talks") + 1);
            added = f.add(TALK_POINTS[choice]);
        }
        // A gift that could not add anything is neither sold nor taken, even
        // from a wife: her points past the maximum come from greeting and talking.
        Action::Gift(_) | Action::Potion(_) if f.point() >= MAX_POINT => reason = "MaxPoint",
        Action::Gift(count) if count > f.gifts_left() => reason = "NoGifts",
        Action::Gift(count) if count > gifts_to_fill(&f, GIFT_POINT) => reason = "TooMany",
        Action::Gift(count) => {
            let cost = GIFT_GOLD * count;
            let held = crate::api::battle::entry_costs::held(&mut *db, a, "Currency", 3).await?;
            let paid = crate::db::query("UPDATE user_info SET gold=gold-$1 WHERE account_id=$2 AND gold-$3>=$1")
                .bind(cost).bind(a).bind(held).execute(&mut *db).await?;
            if paid.rows_affected() == 1 {
                f.state["Gifts"] = json!(n(&f.state, "Gifts") + count);
                added = f.add((GIFT_POINT * count).min(MAX_POINT - f.point()));
            } else {
                reason = "NoGold";
            }
            let gold: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&mut *db).await?;
            out["Gold"] = json!(gold);
        }
        Action::Potion(count) if count > gifts_to_fill(&f, POTION_POINT) => reason = "TooMany",
        Action::Potion(count) if count > potions(&mut *db, a).await? => reason = "NoPotion",
        Action::Potion(count) => {
            out["Items"] = json!([crate::api::inventory::item::consume(&mut *db, a, HEART_POTION, count as i32).await?]);
            added = f.add((POTION_POINT * count).min(MAX_POINT - f.point()));
            out["Potions"] = json!(potions(&mut *db, a).await?);
        }
    }
    if reason.is_empty() {
        f.save(db, a).await?;
    }
    show(&mut out, &f);
    out["Added"] = json!(added);
    out["LevelUp"] = json!(f.level() > before);
    out["Reason"] = json!(reason);
    Ok(out)
}

async fn run(s: &AppState, a: i64, action: Action) -> Result<Json<Value>> {
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *tx, a).await?;
    let out = act(&mut tx, a, action, today()).await?;
    tx.commit().await?;
    Ok(Json(out))
}

pub async fn get(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let a = Request::parse(&body)?.account(&s)?;
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *tx, a).await?;
    let out = view(&mut tx, a, today()).await?;
    tx.commit().await?;
    Ok(Json(out))
}

pub async fn save(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let hero = req.text("HeroIndex").parse().unwrap_or(0);
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *tx, a).await?;
    let residents = residents(&mut tx, a).await?;
    store(&mut tx, a, hero, &residents).await?;
    let out = view(&mut tx, a, today()).await?;
    tx.commit().await?;
    Ok(Json(out))
}

pub async fn greet(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let a = Request::parse(&body)?.account(&s)?;
    run(&s, a, Action::Greet).await
}

pub async fn talk(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    run(&s, a, Action::Talk(choice(req.text("Question"), req.text("Choice"))?)).await
}

fn choice(question: &str, choice: &str) -> Result<usize> {
    match (question.parse::<i64>(), choice.parse::<usize>()) {
        (Ok(q), Ok(c)) if (0..QUESTIONS).contains(&q) && c < TALK_POINTS.len() => Ok(c),
        _ => Err(ServerError::InvalidRequest("BadChoice".into())),
    }
}

/// A request without `Kind` and `Count` is one gift of gold.
pub async fn gift(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let count = req.number("Count", 1)?;
    if !(1..=100).contains(&count) {
        return Err(ServerError::InvalidRequest("BadCount".into()));
    }
    let action = match req.text("Kind") {
        "" | "Gold" => Action::Gift(count),
        "Potion" => Action::Potion(count),
        _ => return Err(ServerError::InvalidRequest("BadKind".into())),
    };
    run(&s, a, action).await
}

#[cfg(test)]
#[path = "home_tests.rs"]
mod tests;
