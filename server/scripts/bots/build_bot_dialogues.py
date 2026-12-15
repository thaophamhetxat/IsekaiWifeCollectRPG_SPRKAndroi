#!/usr/bin/env python3
"""Build server/tables/BotDialogues.json: what the smart bots say in Guild
chat (server/src/api/community/bot_life.rs).

A bot only speaks after it really did the thing (tower floor climbed, gear
worn, star raised, duel played, ...). The server picks a line for the bot's
trait and the situation, fills the placeholders with real data and avoids the
last lines the bot used.

Situations (the real action behind each one)
  guild_greet      greets the guild                       {player} {guild}
  guild_boss       hit the guild raid boss                {guild}
  guild_donate     contributed to the guild fund          {guild}
  new_costume      put a new costume on a Hero            {hero}
  rank_up          climbed the Arena ranking              {rank}
  vip_gear         wears better gear                      {item} {stat} {hero}
  enhance_success  raised a piece's star                  {item} {stat}
  trash_talk       Arena duel result (won/lost)           {player} {rank}
  world_boss       World Boss attempt that beat its best  {boss} {rank}
  tower_climb      climbed the tower                      {floor}
  map_farm         cleared a story stage                  {stage} {gold}
Each situation holds `common` lines (any trait) and `traits` lines (more
likely for that trait). `trash_talk` also has `lost` lines, said after a loss.

Placeholders: {player} {guild} {boss} {rank} {item} {stat} {floor} {stage}
{hero} {gold}. Lines stay under 200 characters, in Vietnamese, never mention
online/offline/AI/bot and never insult.

Usage (repository root):
  python -I server/scripts/bots/build_bot_dialogues.py
  python -I server/scripts/bots/build_bot_dialogues.py --check
"""
import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "server/tables/BotDialogues.json"
TRAITS = ["diligent", "lazy", "pvp_lover", "guild_lover", "collector", "hothead", "friendly", "gear_lover",
          "enhancer", "trash_talker", "world_boss_lover", "tower_climber", "map_farmer"]
PLACEHOLDERS = {"player", "guild", "boss", "rank", "item", "stat", "floor", "stage", "hero", "gold", "mode"}
FORBIDDEN = re.compile(r"\b(online|offline|bot|server|máy chủ)\b|\bAI\b", re.I)
# "ai" is also a Vietnamese word ("có ai không"): only the capitals AI are banned.

SITUATIONS = {
    "guild_greet": {
        "common": [
            "Chào cả nhà {guild}, hôm nay mọi người khoẻ không?",
            "Mình vào rồi đây, {guild} có ai đang rảnh không?",
            "Chào buổi mới nhé cả guild, chúc mọi người đánh đâu thắng đó!",
            "Hôm nay {guild} mình cố gắng thêm một chút nha mọi người.",
        ],
        "traits": {
            "friendly": ["Chào {player} và cả nhà! Có gì cần giúp cứ nói mình nhé.",
                         "Chúc cả {guild} một ngày vui, {player} nhớ nghỉ ngơi đúng giờ nha!",
                         "Mới vào đã thấy {guild} đông vui, mình thích không khí này ghê."],
            "lazy": ["Mình ghé xíu rồi đi ngủ tiếp, chào cả nhà.",
                     "Hôm nay làm vài việc nhẹ thôi, chào {guild} nhé.",
                     "Chào mọi người, cho mình ngồi thở một lát đã."],
            "diligent": ["Sáng nay mình lên đủ nhiệm vụ rồi, {guild} đã điểm danh chưa?",
                         "Chào {guild}, ai chưa điểm danh nhớ vào nhé!",
                         "Một ngày mới, danh sách việc của mình dài lắm, cố lên nào."],
            "guild_lover": ["{guild} là nhà của mình, chào cả nhà, nhớ góp quỹ nha!",
                            "Chào {player}, hôm nay {guild} mình đánh Raid cùng nhau nhé?",
                            "Cả guild ơi, nhớ điểm danh để {guild} lên cấp nhanh hơn!"],
            "hothead": ["Chào {guild}, hôm nay ai thách đấu thì lên đây luôn!",
                        "Mình vào rồi, đừng để mình đợi lâu đấy nhé!"],
            "trash_talker": ["Chào cả nhà, {player} đã sẵn sàng bị mình dẫn trước chưa?",
                             "Đội hình hôm nay của mình bá lắm, ai muốn thử thì nói nhé!"],
        },
    },
    "guild_boss": {
        "common": [
            "Vừa tung đòn lên Boss Raid của {guild}, mọi người đánh nốt giúp mình nhé!",
            "Mình đã đánh Raid hôm nay rồi, {guild} nhớ dùng hết lượt nha.",
            "Boss Raid của {guild} còn khá nhiều máu, cả nhà cùng xông lên nào!",
        ],
        "traits": {
            "guild_lover": ["Mình vừa đánh Raid cho {guild} xong, ai chưa đánh thì tranh thủ nhé!",
                            "Boss Raid hôm nay mình đã lên đòn, {guild} cố hạ nó trước khi hết hạn nha!"],
            "diligent": ["Xong lượt Raid của mình rồi, danh sách việc gạch thêm một dòng."],
            "hothead": ["Boss Raid ơi, mình đánh thêm lượt nữa là hạ mày luôn!"],
        },
    },
    "guild_donate": {
        "common": [
            "Mình vừa góp quỹ cho {guild}, mong guild mau lên cấp!",
            "Góp quỹ xong rồi nha {guild}, mỗi người một ít là đủ lớn.",
            "Quỹ {guild} thêm một khoản nhỏ từ mình, cả nhà cùng góp nhé.",
        ],
        "traits": {
            "friendly": ["Mình góp quỹ giúp cả nhà một lượt luôn, {guild} cùng nhau lên cấp nhé!",
                         "Vừa góp quỹ thay mọi người một ít, {player} cũng ghé điểm danh nha."],
            "guild_lover": ["Góp quỹ xong, {guild} sắp mở thêm kỹ năng rồi đó mọi người!"],
        },
    },
    "new_costume": {
        "common": [
            "Vừa đổi trang phục mới cho {hero}, đẹp hơn hẳn luôn!",
            "Trang phục mới của {hero} lên rồi, mọi người xem thử nhé.",
            "Hôm nay {hero} đổi style, nhìn mát mắt ghê.",
        ],
        "traits": {
            "collector": ["Bộ sưu tập trang phục của mình thêm một món cho {hero}, thích quá!",
                          "Mỗi anh hùng một bộ đẹp, giờ tới lượt {hero} thay áo mới rồi!",
                          "Vừa mặc đồ mới cho {hero}, còn thiếu vài bộ nữa là đủ bộ sưu tập."],
        },
    },
    "rank_up": {
        "common": [
            "Mình vừa lên hạng {rank} ở Đấu trường, cảm ơn mọi người cổ vũ!",
            "Đấu trường hôm nay thuận lợi, mình đã đứng hạng {rank}.",
            "Hạng {rank} rồi nha, còn leo tiếp được nữa!",
        ],
        "traits": {
            "pvp_lover": ["Vừa thắng trận Đấu trường, giờ mình hạng {rank}, nhắm top đầu thôi!",
                          "Hạng {rank} ở Đấu trường rồi, ai cùng hạng ra đây đấu một trận nào."],
            "hothead": ["Thắng rồi, hạng {rank}! Ai còn muốn đấu lại thì cứ gọi mình."],
        },
    },
    "vip_gear": {
        "common": [
            "Vừa lên đồ mới {item} ({stat}) cho {hero}, đội hình mạnh lên thấy rõ.",
            "{hero} nhận {item} ({stat}), tốt hơn món cũ nhiều.",
            "Đồ mới {item} đã vào túi, {hero} mặc vừa vặn luôn!",
        ],
        "traits": {
            "gear_lover": ["Vừa lên {item} ({stat}) ngon quá, {hero} của mình sắp bá rồi!",
                           "Săn mãi cuối cùng cũng có {item} ({stat}) cho {hero}, đã thật sự!",
                           "Món {item} ({stat}) này đẹp xuất sắc, {hero} mặc vào là khác liền."],
        },
    },
    "enhance_success": {
        "common": [
            "Cường hoá {item} lên {stat} thành công rồi, hên ghê!",
            "{item} vừa lên {stat}, mình vui quá trời.",
            "Thử cường hoá {item} một lượt, ra {stat} luôn nè!",
        ],
        "traits": {
            "enhancer": ["Cường hoá {item} lên {stat} thành công, ai dám Solo với mình không?",
                         "Lại thêm một món lên cấp: {item} giờ {stat}, cường hoá đúng là nghiện!",
                         "{item} lên {stat} rồi, may mắn hôm nay đứng về phía mình!"],
        },
    },
    "trash_talk": {
        "common": [
            "{player} ơi, lên Đấu trường đấu một trận cho vui đi nào!",
            "Mình vừa thắng một trận Đấu trường, ai muốn thử sức thì cứ gọi.",
        ],
        "traits": {
            "trash_talker": ["{player} đâu, lên Đấu trường xem ai gáy to hơn nào!",
                             "Vừa hạ một đối thủ ở Đấu trường, đội mình ổn áp rồi nhé!",
                             "Ai thách đấu mình cũng nhận, mình đang hạng {rank} đây.",
                             "Thắng trận này nhẹ như không, {player} có muốn thử không?"],
            "hothead": ["Thắng rồi nhé, trận sau ai muốn đấu lại thì mình sẵn sàng!",
                        "Hạng {rank} rồi, đừng để mình đợi nha!"],
            "pvp_lover": ["Một trận Đấu trường nữa vừa xong, mình thắng sát nút!"],
        },
        "lost": {
            "common": ["Thua trận này rồi, mình rút kinh nghiệm cho lần sau nhé.",
                       "Đối thủ hôm nay mạnh thật, chúc mừng bạn thắng."],
            "traits": {
                "hothead": ["Thua trận vừa rồi chưa phục đâu, đấu lại ngay đi!",
                            "Chỉ là sơ suất thôi, lần sau mình đòi lại cả vốn lẫn lãi!"],
                "trash_talker": ["Hôm nay mình nhường một trận cho vui, trận sau nhớ chuẩn bị nhé!",
                                 "Thua một trận thì gáy vẫn không thua, hẹn gặp lại ở Đấu trường!"],
                "pvp_lover": ["Thua trận này, mình chỉnh lại đội hình rồi đấu tiếp."],
            },
        },
    },
    "world_boss": {
        "common": [
            "Vừa đánh Boss Thế giới {boss}, điểm lần này cao hơn lần trước của mình.",
            "Boss {boss} mình đánh xong một lượt, ai đua điểm không?",
            "Thêm một lượt đánh {boss}, kỷ lục của mình đã được cải thiện.",
        ],
        "traits": {
            "world_boss_lover": ["Boss Thế giới {boss} mình vừa phá kỷ lục, hiện đứng hạng {rank} rồi!",
                                 "Đánh {boss} xong, điểm mới của mình hạng {rank}, ai đua điểm không?",
                                 "Mê Boss Thế giới thật sự, lượt này {boss} bị mình đánh đau hơn hôm qua!"],
        },
    },
    "tower_climb": {
        "common": [
            "Vừa leo qua tầng {floor} của tháp, tầng sau khó hơn hẳn!",
            "Tháp đã lên tới tầng {floor}, mình đi tiếp đây.",
            "Tầng {floor} của tháp xong rồi, cả nhà có ai cùng leo không?",
        ],
        "traits": {
            "tower_climber": ["Vừa leo qua tầng {floor} của tháp, tầng sau khó hơn hẳn nhưng mình thích!",
                              "Không dừng lại được, tháp đã tới tầng {floor} rồi, mai leo tiếp!",
                              "Tầng {floor}! Mỗi tầng một chút khó hơn, nhưng mình sẽ lên tới đỉnh."],
        },
    },
    "map_farm": {
        "common": [
            "Mình vừa đi ải {stage}, thu về {gold} vàng, cũng khá đó.",
            "Cày xong ải {stage}, ví thêm {gold} vàng.",
            "Ải {stage} mình đã qua, nhận được {gold} vàng rồi.",
        ],
        "traits": {
            "map_farmer": ["Đang cày ải {stage} kiếm vàng, được {gold} vàng, ai cần kéo ải thì gọi mình nhé!",
                           "Ải {stage} này mình thuộc làu rồi, mỗi lượt được {gold} vàng, cày đều tay thôi.",
                           "Vừa xong ải {stage}, thêm {gold} vàng vào túi, mai cày tiếp!"],
        },
    },
}

# What a friendly bot mails the player (no gift, at most once a week).
MAIL = {
    "titles": ["Lời chúc từ {nick}", "Chúc {player} một tuần vui vẻ", "{nick} gửi lời hỏi thăm"],
    "bodies": [
        "Chào {player}, mình là {nick} trong {guild}. Chúc bạn một tuần thật nhiều niềm vui và nhiều trận thắng nhé!",
        "Chào {player}, {nick} đây. Cảm ơn bạn đã ở cùng {guild}, chúc bạn chơi game vui và luôn mạnh khoẻ!",
        "{player} ơi, {nick} ở {guild} gửi lời chúc: tuần này cầu cho bạn rớt nhiều đồ xịn và đánh đâu thắng đó!",
    ],
}

# Mails after a memorable match against the player (Arena or Solo). `player_won`:
# the bot lost; `bot_won`: the bot won. Lines name the real result.
REMATCH = {
    "player_won": {
        "titles": ["Trận {mode} vừa rồi", "{nick} muốn đấu lại", "Hẹn {player} một trận nữa", "Thua rồi, nhưng chưa xong đâu"],
        "bodies": {
            "common": [
                "{player} ơi, {nick} vừa thua bạn ở {mode}. {hero} của bạn đánh hay thật, hẹn trận sau mình gỡ lại nhé.",
                "Mình là {nick}. Trận {mode} vừa rồi {player} thắng, mình ghi nhớ rồi. Lần sau {hero} chưa chắc đã dễ như vậy đâu.",
                "Thua {player} một trận ở {mode}, mình đang nghĩ cách đấu lại. Hẹn gặp lại nhé!",
            ],
            "traits": {
                "friendly": ["{player} giỏi quá, {nick} xin chúc mừng trận thắng ở {mode}! {hero} của bạn mạnh thật, lần sau đấu tiếp nhé.",
                             "Chúc mừng {player} thắng {nick} ở {mode}! Mình học được nhiều lắm, hẹn bạn một trận nữa."],
                "hothead": ["{player}, trận {mode} vừa rồi mình lỡ thua, nhưng đừng mừng sớm! {nick} sẽ đòi lại ngay lần sau.",
                            "Thua một trận chưa là gì, {player}. {nick} thách bạn đấu lại ở {mode}, lần này mình không nhường {hero} đâu!"],
                "trash_talker": ["{player} may mắn thôi, thắng {nick} một trận ở {mode} mà đã vội vui à? Hẹn trận sau mình cho {hero} biết tay.",
                                 "Hứ, {nick} chỉ lỡ chân ở {mode} thôi nhé {player}. Đấu lại đi, mình sẽ gỡ cho bằng được!"],
                "pvp_lover": ["{player} ơi, trận {mode} vừa rồi hay lắm, {nick} mê quá. Đấu lại ngay khi bạn rảnh nhé!",
                              "Thua {player} ở {mode} mà {nick} lại thấy vui, vì {hero} của bạn đánh quá hay. Mình rút kinh nghiệm rồi, đấu lại thôi!"],
            },
        },
    },
    "bot_won": {
        "titles": ["Trận {mode} hôm nay", "{nick} chào {player}", "Một trận đáng nhớ", "Gỡ lại được rồi nhé"],
        "bodies": {
            "common": [
                "Chào {player}, {nick} đây. Trận {mode} vừa rồi mình thắng sát nút, cảm ơn bạn đã đấu cùng. {hero} của bạn rất đáng gờm!",
                "{player} ơi, mình thắng bạn một trận ở {mode}, nhưng {hero} của bạn khiến mình toát mồ hôi đấy. Hẹn trận sau!",
                "Mình là {nick}, vừa thắng {player} ở {mode}. Đấu vui lắm, hẹn gặp lại!",
            ],
            "traits": {
                "friendly": ["Cảm ơn {player} đã đấu một trận hay ở {mode}! {nick} may mắn thắng thôi, lần sau chưa biết ai hơn ai đâu.",
                             "{player} ơi, trận {mode} vừa rồi {nick} thắng nhưng bạn đánh rất đẹp. Mình mời bạn đấu tiếp nhé!"],
                "hothead": ["{player}, trận {mode} vừa rồi {nick} thắng rồi nhé! Muốn đòi lại thì cứ đến, mình luôn sẵn sàng.",
                            "Thắng {player} một trận ở {mode} thấy sướng thật. {nick} thách bạn đấu lại bất cứ lúc nào!"],
                "trash_talker": ["{player} này, {nick} vừa thắng bạn ở {mode} đấy. {hero} mạnh thì mạnh, nhưng vẫn chưa đủ đâu nhé!",
                                 "Hehe, {nick} thắng {player} ở {mode} rồi nha. Muốn gỡ thì luyện thêm đi!"],
                "pvp_lover": ["{player} ơi, trận {mode} vừa rồi {nick} thắng, nhưng mình học được nhiều từ {hero} của bạn. Đấu thêm trận nữa nhé!",
                              "{nick} thắng {player} ở {mode} và thấy rất đã. Hẹn bạn một trận nữa thật sớm!"],
            },
        },
    },
}

# A phrase ending per voice_style, added to a line that does not end in ! or ?
ENDINGS = {
    "vui_ve": [" nhé!", " nha!", " hihi."],
    "dieu_dam": [".", ".", " nhé."],
    "soi_noi": ["!", " luôn!", "!!"],
    "lem_linh": [" đó nha.", " chứ bộ.", " nè."],
    "ngan_gon": ["", ".", ""],
}


def lines_of(block):
    yield from block.get("common", [])
    for v in block.get("traits", {}).values():
        yield from v


def validate(data):
    sit = data["Situations"]
    assert set(sit) == set(SITUATIONS)
    texts = []
    for name, block in sit.items():
        assert block["common"], name
        assert set(block.get("traits", {})) <= set(TRAITS), name
        texts += list(lines_of(block))
        if "lost" in block:
            assert block["lost"]["common"] and set(block["lost"].get("traits", {})) <= set(TRAITS)
            texts += list(lines_of(block["lost"]))
    texts += data["Mail"]["titles"] + data["Mail"]["bodies"]
    for side in data["Rematch"].values():
        assert len(side["titles"]) >= 3 and side["bodies"]["common"]
        assert set(side["bodies"]["traits"]) <= set(TRAITS)
        texts += side["titles"] + list(lines_of(side["bodies"]))
        # A mail names the player and the real mode of the match.
        assert all("{player}" in t and "{mode}" in t for t in lines_of(side["bodies"])), side
    for t in texts:
        assert len(t) < 200, t
        assert not (re.search(r"\b(online|offline|bot|server|máy chủ)\b", t, re.I) or re.search(r"\bAI\b", t)), t
        assert set(re.findall(r"\{(\w+)\}", t)) <= PLACEHOLDERS | {"nick"}, t
    assert len(texts) == len(set(texts)), "duplicate lines"
    # Every trait has at least two lines for each situation (common lines count).
    for name, block in sit.items():
        for trait in TRAITS:
            assert len(block["common"]) + len(block.get("traits", {}).get(trait, [])) >= 2, (name, trait)
    return len(texts)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    data = {"Situations": SITUATIONS, "Mail": MAIL, "Rematch": REMATCH, "Endings": ENDINGS}
    count = validate(data)
    body = json.dumps(data, ensure_ascii=False, indent=1) + "\n"
    if args.check:
        same = OUT.exists() and OUT.read_text(encoding="utf8") == body
        print("BotDialogues.json is up to date" if same else "BotDialogues.json is stale")
        return 0 if same else 1
    OUT.write_text(body, encoding="utf8")
    print(count, "lines ->", OUT.relative_to(ROOT))
    return 0


if __name__ == "__main__":
    sys.exit(main())
