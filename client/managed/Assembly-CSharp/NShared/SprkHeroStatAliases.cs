using System.Collections.Generic;

namespace NShared;

// Heroes SPRK adds (boss/NPC turned hero) borrow a released peer's base stat rows.
// CreatureStarGradeStatTable cannot be rebuilt by client/tools/JitTables (its stat
// columns are folded into a lookup when the game loads it), so a new hero has no
// star-grade rows; CreatureStatDataContainer would then give it all-zero stats.
// A hero listed here uses its peer's CreatureLevelStatTable2 and
// CreatureStarGradeStatTable rows whenever it has none of its own.
// See docs/heroes/siegfried.md.
public static class SprkHeroStatAliases
{
	private static readonly Dictionary<int, int> Peers = new Dictionary<int, int>
	{
		// Siegfried (Warrior, Physical) -> Priscilla.
		{ 103, 44 },
		// His Room of Ordeals bosses (Prompt 3B2 fix) -> Priscilla's (monster growth factors):
		// awakening 9103 -> Dark Priscilla 544, transcendence 9104 -> Light Priscilla 644.
		{ 9103, 544 },
		{ 9104, 644 }
	};

	public static bool TryGetPeer(int creatureIndex, out int peerIndex)
	{
		return Peers.TryGetValue(creatureIndex, out peerIndex);
	}
}
