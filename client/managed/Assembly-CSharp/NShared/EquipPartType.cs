namespace NShared;

[JsonSerializable(Javascript = true)]
public enum EquipPartType
{
	None = 0,
	Weapon = 1,
	Armor = 2,
	Accessory = 3,
	SecondGear = 4,
	Artifact = 5,
	Orb = 6,
	Treasure = 7,
	__MAX__ = 8,
	/// <summary>SPRK: the wedding ring (hero position 11). Outside __MAX__ so the loops over
	/// ordinary gear, presets and filters never include it.</summary>
	Ring = 11,
	EnhanceStone = 100,
	WeaponArmorSecondGear = 200,
	WeaponArmor = 201,
	WeaponSecondGear = 202,
	ArmorSecondGear = 203
}
