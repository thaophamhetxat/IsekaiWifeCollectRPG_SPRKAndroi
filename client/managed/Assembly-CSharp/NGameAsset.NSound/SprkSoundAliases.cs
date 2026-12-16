using System;
using System.Collections.Generic;
using UnityEngine;

namespace NGameAsset.NSound;

// Sound codes that SPRK builds from other sound codes when the sound table has none.
// Skill sounds are looked up as "BeginFireSkill.<SkillIndex>"; Siegfried (hero 103) borrows
// the raid boss's skills, so his codes reuse the boss's effect clips. The boss's own voice
// clips (ClipData.IsVoice) are dropped and the hero's line (Voice) is played instead, at the
// boss voice's time, in each language the voice has. TimeScale follows the hero's shorter
// skill (the node tree plays the clip faster). Victory.Hero.Siegfried does not exist either:
// it plays his victory line. A code the table has is never replaced. See
// docs/heroes/siegfried.md.
public static class SprkSoundAliases
{
	private sealed class Alias
	{
		public string Code;

		public string Source;

		// Optional voice code inserted in place of the source's voice clips.
		public string Voice;

		// Where the voice starts when the source has no voice clip (ms, before scaling).
		public int VoiceTickMs;

		public double TimeScale = 1.0;

		// Effect clips are kept; false keeps only the voice (an alias of a voice line).
		public bool KeepEffects = true;

		public string CreatureCode;
	}

	private static readonly Alias[] Aliases = new Alias[7]
	{
		// Auto attack: 2.8 s clip played in 1.4 s.
		new Alias { Code = "BeginFireSkill.10300", Source = "BeginFireSkill.3591000", TimeScale = 0.5, CreatureCode = "Hero.Siegfried" },
		// S1: 4.0 s clip played in 3.2 s.
		new Alias { Code = "BeginFireSkill.10310", Source = "BeginFireSkill.3591010", Voice = "Voice.Hero.Siegfried.Casting1", TimeScale = 0.8, CreatureCode = "Hero.Siegfried" },
		new Alias { Code = "BeginFireSkill.10320", Source = "BeginFireSkill.3591031", Voice = "Voice.Hero.Siegfried.Casting2", CreatureCode = "Hero.Siegfried" },
		// S3: the boss sequence at SprkNodeTreeAliases.SiegfriedS3TimeScale x length.
		new Alias { Code = "BeginFireSkill.10330", Source = "BeginFireSkill.3591020", Voice = "Voice.Hero.Siegfried.Casting3", TimeScale = NGame2.NNodeTree.SprkNodeTreeAliases.SiegfriedS3TimeScale, CreatureCode = "Hero.Siegfried" },
		new Alias { Code = "Victory.Hero.Siegfried", Source = "Voice.Hero.Siegfried.Victory1", KeepEffects = false, CreatureCode = "Hero.Siegfried" },
		// Recruit and transcendence scenes borrowed from Theo (SprkNodeTreeFallbacks): his effect
		// sounds with Siegfried's own lines instead of Theo's.
		new Alias { Code = "Get.Siegfried", Source = "Get.Theo", Voice = "Voice.Hero.Siegfried.Get1", CreatureCode = "Hero.Siegfried" },
		new Alias { Code = "Transcendence.Siegfried", Source = "Transcendence.Theo", Voice = "Voice.Hero.Siegfried.Awaken1", CreatureCode = "Hero.Siegfried" }
	};

	private static Alias Find(string code)
	{
		if (string.IsNullOrEmpty(code))
		{
			return null;
		}
		foreach (Alias alias in Aliases)
		{
			if (string.Equals(alias.Code, code, StringComparison.Ordinal))
			{
				return alias;
			}
		}
		return null;
	}

	public static string GetCreatureCode(string code)
	{
		return Find(code)?.CreatureCode ?? string.Empty;
	}

	// load(language, code) reads a sound table entry: language null for the default entry,
	// otherwise the entry's Local version (null when it has none).
	public static SoundData Build(string code, SystemLanguage? language, Func<SystemLanguage?, string, SoundData> load)
	{
		Alias alias = Find(code);
		if (alias == null)
		{
			return null;
		}
		try
		{
			SoundData source = load(language, alias.Source);
			if (source == null)
			{
				return null;
			}
			SoundData voice = null;
			if (alias.Voice != null)
			{
				voice = ((language.HasValue ? load(language, alias.Voice) : null) ?? load(null, alias.Voice));
			}
			SoundData result = new SoundData
			{
				Code = code,
				CreatureCode = alias.CreatureCode ?? source.CreatureCode,
				Language = source.Language
			};
			int voiceTick = -1;
			foreach (ClipData clip in source.ClipList)
			{
				if (clip.IsVoice && alias.KeepEffects)
				{
					// The source's (boss) voice: dropped, its time kept for the hero's line.
					if (voiceTick < 0 && clip.BeginTickMs != null && clip.BeginTickMs.Length > 0)
					{
						voiceTick = Scale(clip.BeginTickMs[0], alias.TimeScale);
					}
					continue;
				}
				if (!clip.IsVoice && !alias.KeepEffects)
				{
					continue;
				}
				result.ClipList.Add(Copy(clip, alias.TimeScale, null));
			}
			if (voice != null)
			{
				int tick = (voiceTick >= 0) ? voiceTick : Scale(alias.VoiceTickMs, alias.TimeScale);
				foreach (ClipData clip in voice.ClipList)
				{
					result.ClipList.Add(Copy(clip, 1.0, tick));
				}
			}
			List<string> names = new List<string>();
			foreach (ClipData clip in result.ClipList)
			{
				result.ContainsLoop |= clip.PlayType == ClipData.EPlayType.Loop;
				names.Add(clip.Name + "@" + ((clip.BeginTickMs != null && clip.BeginTickMs.Length > 0) ? clip.BeginTickMs[0] : 0));
			}
			NGame2.NNodeTree.SprkNodeTreeAliases.Report("[SPRK-SOUND] " + code + " (" + (language.HasValue ? language.Value.ToString() : "default") + ") <- " + alias.Source + ": " + string.Join(", ", names));
			return result;
		}
		catch (Exception ex)
		{
			Debug.LogError("[SPRK-SOUND] alias " + code + " failed: " + ex.Message);
			return null;
		}
	}

	private static int Scale(int tickMs, double scale)
	{
		return (int)Math.Round(tickMs * scale);
	}

	private static ClipData Copy(ClipData clip, double scale, int? offsetMs)
	{
		int[] ticks = clip.BeginTickMs ?? new int[1];
		int[] copy = new int[ticks.Length];
		for (int i = 0; i < ticks.Length; i++)
		{
			copy[i] = Scale(ticks[i], scale) + (offsetMs ?? 0);
		}
		ClipData result = new ClipData();
		result.Open(clip.Name, clip.Volume, copy, clip.PlayType);
		return result;
	}

	// For tests and logs: the codes this table can build.
	public static IEnumerable<string> Codes()
	{
		foreach (Alias alias in Aliases)
		{
			yield return alias.Code;
		}
	}
}
