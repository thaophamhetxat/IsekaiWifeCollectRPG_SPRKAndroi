using System.Collections.Generic;

/// <summary>What the Hero at home says. The questions' numbers and the order of
/// their two answers (A, the one the Hero likes, then B) are what the server
/// (api/home.rs) scores, so keep them in step with its QUESTIONS.</summary>
internal static class SprkHomeLines
{
	internal sealed class Question
	{
		public readonly string Text;

		/// <summary>0: A, 1: B.</summary>
		public readonly string[] Choices;

		public readonly string[] Answers;

		public Question(string text, string a, string answerA, string b, string answerB)
		{
			Text = text;
			Choices = new string[2] { a, b };
			Answers = new string[2] { answerA, answerB };
		}
	}

	/// <summary>A touch's feeling: the lines, and the names the Heroes' tables use for
	/// its gestures (HeroProfileTable.Emoti; every Hero has their own set).</summary>
	internal sealed class Feeling
	{
		public readonly string[] Lines;

		public readonly HashSet<string> Motions;

		/// <summary>The Inn's gesture and voice suit it.</summary>
		public readonly bool Cheerful;

		public Feeling(bool cheerful, string[] lines, params string[] motions)
		{
			Cheerful = cheerful;
			Lines = lines;
			Motions = new HashSet<string>(motions);
		}
	}

	internal static readonly string[] GreetDay = new string[3]
	{
		"Chào buổi sáng! Hôm nay cậu đến sớm ghê.",
		"Cậu tới rồi à? Tớ vừa pha trà xong, ngồi xuống đi.",
		"Hôm nay trời đẹp, thấy cậu là tớ vui rồi."
	};

	internal static readonly string[] GreetNight = new string[3]
	{
		"Khuya rồi mà cậu vẫn ghé thăm tớ sao?",
		"Buổi tối yên tĩnh thế này, có cậu ở cạnh là đủ.",
		"Cậu chưa ngủ à? Ngồi với tớ một lát nhé."
	};

	internal const string GreetedToday = "Hôm nay mình chào nhau rồi mà. Cậu ở lại chơi thêm đi.";

	internal static readonly string[] Thanks = new string[3]
	{
		"Cho tớ thật sao? Cảm ơn cậu nhiều lắm!",
		"Cậu lúc nào cũng chu đáo với tớ.",
		"Tớ sẽ giữ món quà này thật cẩn thận."
	};

	/// <summary>Said once, on reaching the level.</summary>
	internal static readonly Dictionary<int, string> LevelUp = new Dictionary<int, string>
	{
		{ 6, "Ở bên cậu, tớ thấy lòng mình yên lạ thường." },
		{ 11, "Từ khi nào mà tớ cứ mong cậu ghé qua mỗi ngày vậy nhỉ?" },
		{ 16, "Cậu là người quan trọng nhất với tớ ở Orvel này." },
		{ 19, "Tớ muốn ở bên cậu mãi mãi. Cậu có đồng ý không?" }
	};

	internal static readonly Feeling[] Feelings = new Feeling[5]
	{
		new Feeling(true, new string[3] { "Hihi, cậu chạm vào tớ kìa.", "Ở bên cậu lúc nào tớ cũng vui.", "Hôm nay là một ngày đẹp trời!" },
			"Happy", "Happiness", "Joy", "Enjoyable", "Enjoyment", "Smile", "Smile1", "Smile2", "SmallSmile", "SmileSoft", "BrightSmile", "FaintSmile", "Good", "Love", "Wink", "SurpriseSmile"),
		new Feeling(true, new string[3] { "Hahaha, nhột quá đi!", "Cậu làm tớ cười không ngừng được.", "Đừng chọc tớ nữa mà, hihi." },
			"Laugh", "BigLaugh", "LaughBig", "LaughLittle", "Giggle", "Funny", "BigSmile", "Joke"),
		new Feeling(false, new string[3] { "Hôm nay tớ hơi mệt một chút...", "Cậu ở lại với tớ thêm lát nữa nhé.", "Có những ngày lòng tớ nặng trĩu." },
			"Sad", "Sad1", "Sad2", "SadDeep", "Sigh", "Sigh1", "Sigh2", "Gloomy", "gloomy", "Cry", "Worry", "Worry2", "Disappoint", "Alone", "Weak"),
		new Feeling(false, new string[3] { "Đừng chạm vào tớ hoài vậy chứ.", "Tớ đang bận mà...", "Hừ, cậu thật là." },
			"Irritation", "Sulk", "Anger", "Angry", "AngerLittle", "SmallAnger", "Frown", "Glare", "Troublesome", "Dissatisfact", "Dissatisfaction", "DissatisFaction", "Tut", "Scold"),
		new Feeling(true, new string[3] { "Đ-đừng nhìn tớ như vậy...", "Mặt tớ nóng hết cả rồi.", "Cậu làm tớ ngượng quá đi." },
			"Shy", "Shy2", "Coy", "Shame", "Shameful", "Embarrassed", "Embarrass", "Enbarassed", "Awkward", "Awkard", "UneasyLaugh", "ForcedSmile")
	};

	internal static readonly Question[] Questions = new Question[16]
	{
		new Question("Hôm nay trời đẹp quá. Cậu muốn làm gì cùng tớ?",
			"Đi dạo quanh Orvel nhé", "Thật sao? Tớ thích đi dạo với cậu nhất!",
			"Ở nhà nghỉ ngơi thôi", "Ừ, ở nhà cũng ấm cúng mà."),
		new Question("Cậu thích món ăn nào nhất?",
			"Món cậu nấu", "Hihi, vậy để tớ nấu cho cậu thường xuyên nhé.",
			"Món nào cũng được", "Vậy lần sau tớ chọn món nhé."),
		new Question("Nếu được nghỉ một ngày, cậu sẽ làm gì?",
			"Ở bên cậu cả ngày", "Nghe cậu nói vậy tớ vui lắm.",
			"Ngủ bù cả ngày", "Nghỉ ngơi cũng quan trọng mà."),
		new Question("Cậu thấy bộ đồ hôm nay của tớ thế nào?",
			"Rất hợp với cậu", "Thật không? Tớ chọn mãi mới được đấy.",
			"Cũng bình thường", "Ừm... lần sau tớ sẽ chọn kỹ hơn."),
		new Question("Trời sắp mưa rồi, cậu có mang ô không?",
			"Mình dùng chung một ô nhé", "Đi sát vào nhé, đừng để ướt.",
			"Tớ chạy nhanh là được", "Cẩn thận kẻo cảm lạnh đấy."),
		new Question("Cậu có hay mơ thấy gì không?",
			"Mơ thấy cậu", "Tớ cũng hay mơ thấy cậu lắm...",
			"Tớ không nhớ giấc mơ", "Vậy chắc cậu ngủ ngon lắm."),
		new Question("Mùa nào cậu thích nhất?",
			"Mùa nào có cậu bên cạnh", "Cậu dẻo miệng thật đấy.",
			"Mùa thu mát mẻ", "Mùa thu lá vàng đẹp thật."),
		new Question("Nếu tớ buồn, cậu sẽ làm gì?",
			"Ở cạnh cậu đến khi cậu vui", "Có cậu ở đây, tớ không buồn lâu được đâu.",
			"Kể chuyện cười cho cậu", "Haha, tớ chờ nghe đấy."),
		new Question("Cậu muốn nuôi thú cưng gì?",
			"Một chú Raider nhỏ", "Nuôi ở nhà mình luôn nhé!",
			"Tớ không thích nuôi thú", "Ừ, chăm sóc cũng vất vả mà."),
		new Question("Bài hát nào cậu hay nghe?",
			"Bài cậu hay hát", "Vậy tối nay tớ hát cho cậu nghe.",
			"Tớ ít nghe nhạc", "Để tớ giới thiệu cho cậu vài bài hay."),
		new Question("Cậu sợ điều gì nhất?",
			"Sợ mất cậu", "Tớ ở đây mà, đừng lo.",
			"Sợ bóng tối", "Vậy tớ thắp thêm nến nhé."),
		new Question("Cuối tuần này cậu có kế hoạch gì chưa?",
			"Dành hết cho cậu", "Vậy mình đi đâu chơi nhé!",
			"Chưa nghĩ tới", "Hay là mình cùng lên kế hoạch?"),
		new Question("Cậu thấy nhà mình còn thiếu gì không?",
			"Thiếu tiếng cười của cậu", "Cậu này... làm tớ đỏ mặt rồi.",
			"Thêm vài chậu hoa", "Ý hay đấy, mai mình đi mua nhé."),
		new Question("Nếu được một điều ước, cậu ước gì?",
			"Ước ở bên cậu mãi", "Điều ước của tớ cũng giống cậu.",
			"Ước thật nhiều vàng", "Haha, thực tế ghê."),
		new Question("Cậu có mệt không? Dạo này cậu vất vả nhiều rồi.",
			"Thấy cậu là hết mệt", "Vậy cậu cứ ghé qua thường xuyên nhé.",
			"Cũng hơi mệt", "Ngồi xuống nghỉ đi, tớ pha trà cho."),
		new Question("Ngày mai cậu có ghé qua nữa không?",
			"Ngày nào tớ cũng ghé", "Tớ sẽ chờ cậu mỗi ngày.",
			"Để xem đã", "Ừ, khi nào rảnh thì ghé nhé.")
	};
}
