using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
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
//
// Prompt Siegfried 3B2: a clip of an alias can also be shaped (ClipShapes): its playback speed
// (Speed, the AudioSource pitch) or a cut with a fade-out (CutAtMs, measured on the skill's
// own timeline from the cast), and ticks past the skill's end can be moved (LateTicks). S3's
// sword-rain clip (7.4 s from 1.2 s) would otherwise play 3.6 s past the 5.04 s skill.
public static class SprkSoundAliases
{
	public sealed class ClipShape
	{
		// Playback speed (1 = unchanged); also raises the pitch.
		public double Speed = 1.0;

		// Stop the clip at this time of the skill (ms from the cast, 0 = never), fading out over FadeMs.
		public int CutAtMs;

		public int FadeMs;
	}

	// S3's sword rain: speed (the same x0.45 as the picture, 7.45 s -> 3.35 s) or cut at the end
	// of the skill with a fade-out. Chosen by ear on PC (Prompt 3B2, docs/heroes/siegfried.md);
	// SPRK_S3_SOUND=speed|cut overrides it on PC for comparison.
	public const string SiegfriedS3RainClip = "EFFECT3/Common/Swd_thunder_01";

	public static string SiegfriedS3SoundMode = ReadMode();

	private static string ReadMode()
	{
		string value = null;
		try
		{
			value = Environment.GetEnvironmentVariable("SPRK_S3_SOUND");
		}
		catch
		{
		}
		return (value == "speed" || value == "cut") ? value : "cut";
	}

	private static readonly ConditionalWeakTable<ClipData, ClipShape> Shapes = new ConditionalWeakTable<ClipData, ClipShape>();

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

		// Prompt 3B2: the alias's skill length (ms); clips whose scaled tick is past it move to LateTickMs.
		public int SkillMs;

		public int LateTickMs;

		// Clip name -> shape builder (scaled begin tick -> shape).
		public Dictionary<string, Func<int, ClipShape>> ClipShapes;
	}

	private static readonly Alias[] Aliases = new Alias[8]
	{
		// Auto attack: 2.8 s clip played in 1.4 s.
		new Alias { Code = "BeginFireSkill.10300", Source = "BeginFireSkill.3591000", TimeScale = 0.5, CreatureCode = "Hero.Siegfried" },
		// S2 sweep (Prompt 3B2): the boss's phase-2 auto 3591001 has no sound of its own; same as 10300.
		new Alias { Code = "BeginFireSkill.10301", Source = "BeginFireSkill.3591000", TimeScale = 0.5, CreatureCode = "Hero.Siegfried" },
		// S1: 4.0 s clip played in 3.2 s.
		new Alias { Code = "BeginFireSkill.10310", Source = "BeginFireSkill.3591010", Voice = "Voice.Hero.Siegfried.Casting1", TimeScale = 0.8, CreatureCode = "Hero.Siegfried" },
		new Alias { Code = "BeginFireSkill.10320", Source = "BeginFireSkill.3591031", Voice = "Voice.Hero.Siegfried.Casting2", CreatureCode = "Hero.Siegfried" },
		// S3: the boss sequence at SprkNodeTreeAliases.SiegfriedS3TimeScale x length.
		// The boss table plays an Impact-02 at about 100 s (45 s after scaling): moved to the final slash (4.41 s).
		new Alias
		{
			Code = "BeginFireSkill.10330", Source = "BeginFireSkill.3591020", Voice = "Voice.Hero.Siegfried.Casting3", TimeScale = NGame2.NNodeTree.SprkNodeTreeAliases.SiegfriedS3TimeScale, CreatureCode = "Hero.Siegfried",
			SkillMs = 5040, LateTickMs = 4410,
			ClipShapes = new Dictionary<string, Func<int, ClipShape>>
			{
				{ SiegfriedS3RainClip, (int tick) => (SiegfriedS3SoundMode == "speed")
					? new ClipShape { Speed = 1.0 / NGame2.NNodeTree.SprkNodeTreeAliases.SiegfriedS3TimeScale }
					: new ClipShape { CutAtMs = 5040, FadeMs = 600 } }
			}
		},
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
				ClipData copy = Copy(clip, alias.TimeScale, null);
				Reshape(alias, copy);
				result.ClipList.Add(copy);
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

	private static void Reshape(Alias alias, ClipData copy)
	{
		if (alias.SkillMs > 0 && copy.BeginTickMs != null)
		{
			for (int i = 0; i < copy.BeginTickMs.Length; i++)
			{
				if (copy.BeginTickMs[i] >= alias.SkillMs)
				{
					copy.BeginTickMs[i] = alias.LateTickMs;
				}
			}
		}
		if (alias.ClipShapes != null && copy.Name != null && alias.ClipShapes.TryGetValue(copy.Name, out Func<int, ClipShape> shape))
		{
			int tick = (copy.BeginTickMs != null && copy.BeginTickMs.Length > 0) ? copy.BeginTickMs[0] : 0;
			Shapes.Remove(copy);
			Shapes.Add(copy, shape(tick));
		}
	}

	public static ClipShape GetShape(ClipData clip)
	{
		if (clip != null && Shapes.TryGetValue(clip, out ClipShape shape))
		{
			return shape;
		}
		return null;
	}

	// ClipInstance: the clip starts playing.
	public static void OnClipPlay(ClipData clip, NVespa.AudioManager.AudioInstance instance)
	{
		ClipShape shape = GetShape(clip);
		if (shape != null && instance != null && instance._source != null && shape.Speed != 1.0)
		{
			instance._source.pitch = (float)shape.Speed;
			NGame2.NNodeTree.SprkNodeTreeAliases.Report("[SPRK-SOUND] speed " + clip.Name + " x" + shape.Speed.ToString("0.00"));
		}
	}

	// ClipInstance: the clip is playing; skillMs is the time since the sound (the skill) began.
	// Returns false once the clip has been cut.
	public static bool UpdateClip(ClipData clip, NVespa.AudioManager.AudioInstance instance, int skillMs, ref float fadeFromVolume)
	{
		ClipShape shape = GetShape(clip);
		if (shape == null || shape.CutAtMs <= 0 || instance == null || instance._source == null)
		{
			return true;
		}
		if (skillMs >= shape.CutAtMs)
		{
			instance._source.Stop();
			NGame2.NNodeTree.SprkNodeTreeAliases.Report("[SPRK-SOUND] cut " + clip.Name + " at " + skillMs + " ms");
			return false;
		}
		int fadeStart = shape.CutAtMs - shape.FadeMs;
		if (shape.FadeMs > 0 && skillMs >= fadeStart)
		{
			if (fadeFromVolume < 0f)
			{
				fadeFromVolume = instance._source.volume;
			}
			instance._source.volume = fadeFromVolume * (float)(shape.CutAtMs - skillMs) / shape.FadeMs;
		}
		return true;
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
