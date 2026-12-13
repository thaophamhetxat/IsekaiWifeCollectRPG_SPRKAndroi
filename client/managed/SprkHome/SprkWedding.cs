using System;
using System.Collections;
using System.Collections.Generic;
using NGame2.NUI;
using NGame2.NUI.NWindow;
using NVespa.NSingleton;

/// <summary>
/// Lễ đường: proposing to and marrying the Heroes of the Nhà room (server
/// /sprk/wedding/*). <see cref="SprkWeddingWindow"/> is the hall and the
/// ceremony room.
/// </summary>
internal static class SprkWedding
{
	private static bool opening;

	/// <summary>The avatar reached Lễ đường, or its button was pressed.</summary>
	public static void OpenHall()
	{
		if (opening || SceneAutoBehaviour<SprkHomeManagement>.instance.IsOpenedAny())
		{
			return;
		}
		opening = true;
		Call("get", 0, delegate(SprkWeddingState state)
		{
			opening = false;
			SprkWeddingWindow window = SceneAutoBehaviour<SprkHomeManagement>.instance.Window<SprkWeddingWindow>();
			if (window != null)
			{
				window.Enter(state);
			}
		}, delegate(string error)
		{
			opening = false;
			CenterMessage.Open(error);
		});
	}

	/// <summary>POST /sprk/wedding/{action}.</summary>
	internal static void Call(string action, int hero, Action<SprkWeddingState> onSuccess, Action<string> onFail)
	{
		SprkHome.Post("wedding/" + action, "SprkWedding", hero > 0 ? "&HeroIndex=" + hero : "", delegate(IDictionary reply)
		{
			onSuccess(new SprkWeddingState(reply));
		}, delegate(bool loggedIn)
		{
			onFail(!loggedIn ? "Chưa đăng nhập."
				: action == "get" ? "Chưa mở được Lễ đường, thử lại nhé."
				: "Chưa thực hiện được, thử lại nhé.");
		});
	}
}

/// <summary>A reply of /sprk/wedding/*.</summary>
internal sealed class SprkWeddingState
{
	internal sealed class Person
	{
		public int Hero;

		/// <summary>"Lv.19 — Vị hôn thê".</summary>
		public string Title;

		/// <summary>The wedding's date and the days since; only of a wife.</summary>
		public string Date;

		public int Days;
	}

	/// <summary>Who can be proposed to.</summary>
	public readonly List<Person> Eligible;

	public readonly List<Person> Spouses;

	/// <summary>Who was proposed to and waits for the wedding, or 0.</summary>
	public readonly int Fiancee;

	/// <summary>The friendship a proposal needs.</summary>
	public readonly int Point;

	/// <summary>ATK, HP and DEF of a married Hero's buff.</summary>
	public readonly int[] Buff = new int[3];

	/// <summary>Why nothing was done: NotAllowed, NotEnoughPoint, Married, NotProposed; else empty.</summary>
	public readonly string Reason;

	/// <summary>The equipment a wedding gave: the ring (EquipItemInfo).</summary>
	public readonly List<IDictionary> EquipItems = new List<IDictionary>();

	/// <summary>The items a wedding gave (ItemResultInfo).</summary>
	public readonly List<IDictionary> Items = new List<IDictionary>();

	public SprkWeddingState(IDictionary reply)
	{
		Eligible = People(reply["Eligible"]);
		Spouses = People(reply["Spouses"]);
		Fiancee = Convert.ToInt32(reply["Fiancee"]);
		Point = Convert.ToInt32(reply["Point"]);
		IList buff = (IList)reply["Buff"];
		for (int i = 0; i < Buff.Length; i++)
		{
			Buff[i] = Convert.ToInt32(buff[i]);
		}
		Reason = reply["Reason"] as string ?? "";
		foreach (object item in (IList)reply["EquipItems"] ?? new object[0])
		{
			EquipItems.Add((IDictionary)item);
		}
		foreach (object item in (IList)reply["Items"])
		{
			Items.Add((IDictionary)item);
		}
	}

	public Person Spouse(int hero)
	{
		return Spouses.Find((Person person) => person.Hero == hero);
	}

	private static List<Person> People(object list)
	{
		List<Person> people = new List<Person>();
		foreach (object item in (IList)list)
		{
			IDictionary person = (IDictionary)item;
			people.Add(new Person
			{
				Hero = Convert.ToInt32(person["HeroIndex"]),
				Title = person["Title"] as string ?? "",
				Date = person.Contains("Date") ? person["Date"] as string ?? "" : "",
				Days = person.Contains("Days") ? Convert.ToInt32(person["Days"]) : 0
			});
		}
		return people;
	}
}

/// <summary>What is said in the ceremony room.</summary>
internal static class SprkWeddingLines
{
	internal struct Line
	{
		/// <summary>The priest's line, or the Hero's.</summary>
		public bool Priest;

		public string Text;

		public Line(bool priest, string text)
		{
			Priest = priest;
			Text = text;
		}
	}

	public const string PriestName = "Cha xứ";

	public static readonly Line[] Ceremony = new Line[4]
	{
		new Line(priest: true, "Hôm nay, trước sự chứng giám của các vị thần, hai con đến đây để kết thành bạn đời."),
		new Line(priest: true, "Con có đồng ý ở bên người này, dù vui hay buồn, dù khỏe mạnh hay ốm đau, trọn đời không rời xa không?"),
		new Line(priest: false, "Con đồng ý. Từ nay về sau, tớ sẽ ở bên cậu mãi mãi."),
		new Line(priest: true, "Vậy hai con hãy trao nhẫn cho nhau, làm vật định tình.")
	};

	/// <summary>A wife's, one at each talk.</summary>
	public static readonly string[] Couple = new string[3]
	{
		"Nơi này là nơi mình đã thề nguyện bên nhau đấy.",
		"Cậu còn nhớ ngày cưới của mình không? Tớ nhớ rõ lắm.",
		"Ở bên cậu, ngày nào cũng như ngày cưới vậy."
	};

	public static string Confirm(string hero)
	{
		return "Kết hôn với " + hero + "? Sau lễ cưới, " + hero + " sẽ trở thành bạn đời của bạn và nhận nhẫn Vật định tình " + hero + ".";
	}

	public static string Ring(string hero)
	{
		return "Đã nhận Vật định tình " + hero + ". Chúc hai bạn trăm năm hạnh phúc!";
	}
}
