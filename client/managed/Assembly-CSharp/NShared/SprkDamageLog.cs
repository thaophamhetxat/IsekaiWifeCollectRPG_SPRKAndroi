using System;
using System.Globalization;
using System.IO;

namespace NShared;

// Balance measurement only: with the environment variable SPRK_DAMAGE_LOG naming a file, every
// damage event is appended to it as a tab-separated line (wall-clock time, attacker creature
// index and uid, skill, fired skill, operation, damage, critical, target creature index).
// Unset (players, phones), it does nothing. Used to compare Siegfried (hero 103) with Priscilla
// (44) per skill; see docs/heroes/siegfried.md.
public static class SprkDamageLog
{
	private const string Variable = "SPRK_DAMAGE_LOG";

	private static readonly object Lock = new object();

	private static string _path;

	private static bool _read;

	private static string Path
	{
		get
		{
			if (!_read)
			{
				_read = true;
				try
				{
					string value = Environment.GetEnvironmentVariable(Variable);
					_path = string.IsNullOrEmpty(value) ? null : value;
				}
				catch (Exception)
				{
					_path = null;
				}
			}
			return _path;
		}
	}

	// Balance measurement only: one free-text line (wall-clock time, "NOTE", text), same gate as Write.
	public static void Note(string text)
	{
		string path = Path;
		if (path == null)
		{
			return;
		}
		try
		{
			lock (Lock)
			{
				File.AppendAllText(path, string.Join("\t", DateTime.Now.ToString("HH:mm:ss.fff", CultureInfo.InvariantCulture), "NOTE", text) + Environment.NewLine);
			}
		}
		catch (Exception)
		{
		}
	}

	public static void Write(BattleCreature attacker, BattleCreature target, SkillData skillData, SkillData firedSkillData, int operationNo, long damage, DamageFlag damageFlag)
	{
		string path = Path;
		if (path == null)
		{
			return;
		}
		try
		{
			string line = string.Join("\t", DateTime.Now.ToString("HH:mm:ss.fff", CultureInfo.InvariantCulture), (attacker != null) ? attacker.CreatureIndex.ToString(CultureInfo.InvariantCulture) : "0", (attacker != null) ? attacker.Uid.ToString(CultureInfo.InvariantCulture) : "0", (skillData?.Index ?? 0).ToString(CultureInfo.InvariantCulture), (firedSkillData?.Index ?? 0).ToString(CultureInfo.InvariantCulture), operationNo.ToString(CultureInfo.InvariantCulture), damage.ToString(CultureInfo.InvariantCulture), ((damageFlag & DamageFlag.Critical) != 0) ? "1" : "0", (target != null) ? target.CreatureIndex.ToString(CultureInfo.InvariantCulture) : "0");
			lock (Lock)
			{
				File.AppendAllText(path, line + Environment.NewLine);
			}
		}
		catch (Exception)
		{
		}
	}
}
