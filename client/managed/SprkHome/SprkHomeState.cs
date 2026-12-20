using System;
using System.Collections;
using System.Collections.Generic;

/// <summary>A reply of /sprk/home/*: who is at home, the friendship with them and
/// today's turns, plus what the last button did.</summary>
internal sealed class SprkHomeState
{
	/// <summary>0: the account has no Hero who may live here.</summary>
	public readonly int Hero;

	/// <summary>The owned Heroes who may live here.</summary>
	public readonly List<int> Heroes = new List<int>();

	public readonly int Point;

	public readonly int MaxPoint;

	public readonly int Level;

	public readonly string Title;

	public readonly int GiftsLeft;

	public readonly int GiftsPerDay;

	public readonly int GiftGold;

	public readonly int GiftPoint;

	public readonly int Added;

	public readonly bool LevelUp;

	/// <summary>Why a button gave nothing: Greeted, NoTalks, NoGifts, NoGold, MaxPoint, TooMany, NoPotion.</summary>
	public readonly string Reason;

	/// <summary>The account's gold after a gift; -1 in other replies.</summary>
	public readonly long Gold;

	public readonly bool Married;

	/// <summary>A wife's Điểm tình nghĩa: what she earned past MaxPoint, spent on her ring (server home.rs).</summary>
	public readonly int Bond;

	/// <summary>Heart potions in the bag, and the points each gives.</summary>
	public readonly int Potions;

	public readonly int PotionPoint;

	/// <summary>The potions a gift took (ItemResultInfo).</summary>
	public readonly List<IDictionary> Items = new List<IDictionary>();

	public SprkHomeState(IDictionary reply)
	{
		Hero = Int(reply, "HeroIndex");
		if (reply["Heroes"] is IList heroes)
		{
			foreach (object hero in heroes)
			{
				Heroes.Add(Convert.ToInt32(hero));
			}
		}
		Point = Int(reply, "Point");
		MaxPoint = Has(reply, "MaxPoint") ? Math.Max(1, Int(reply, "MaxPoint")) : 10000;
		Level = Int(reply, "Level");
		Title = Text(reply, "Title");
		GiftsLeft = Int(reply, "GiftsLeft");
		GiftsPerDay = Int(reply, "GiftsPerDay");
		GiftGold = Int(reply, "GiftGold");
		GiftPoint = Int(reply, "GiftPoint");
		Added = Int(reply, "Added");
		LevelUp = Has(reply, "LevelUp") && Convert.ToBoolean(reply["LevelUp"]);
		Reason = Text(reply, "Reason");
		Gold = Has(reply, "Gold") ? Convert.ToInt64(reply["Gold"]) : -1L;
		Married = Has(reply, "Married") && Convert.ToBoolean(reply["Married"]);
		Bond = Int(reply, "Bond");
		Potions = Int(reply, "Potions");
		PotionPoint = Int(reply, "PotionPoint");
		if (reply["Items"] is IList items)
		{
			foreach (object item in items)
			{
				Items.Add((IDictionary)item);
			}
		}
	}

	/// <summary>"Lv.6 — Crush đơn phương"; below the first level there is no title yet.</summary>
	public string LevelText => "Lv." + Level + (Title != "" ? " — " + Title : "");

	private static bool Has(IDictionary reply, string key)
	{
		return reply.Contains(key) && reply[key] != null;
	}

	private static int Int(IDictionary reply, string key)
	{
		return Has(reply, key) ? Convert.ToInt32(reply[key]) : 0;
	}

	private static string Text(IDictionary reply, string key)
	{
		return Has(reply, key) ? reply[key].ToString() : "";
	}
}
