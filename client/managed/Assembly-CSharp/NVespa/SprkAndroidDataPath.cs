using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using NGameAsset;
using NGameAsset.NPatch;
using NPatchGenerator;
using NShared;
using NVespa.NGlobal;
using NVespa.NSingleton;
using UnityEngine;

namespace NVespa;

/// <summary>
/// Quản lý đường dẫn Data Offline thống nhất trên Android (Stage H — Việc 1, 2, 3):
/// - Dùng chung đúng 1 khóa `PlayerPrefs` (`SprkOfflineDataPath`) và cùng đường dẫn mặc định
///   `Application.persistentDataPath + "/sprk-client/"` với `SprkOfflineBoot` (HybridBootstrap)
///   và màn hình Setting (`SprkOfflineDataSettings`).
/// - Chỉ kích hoạt khi `Application.platform == RuntimePlatform.Android`; client PC giữ nguyên 100%.
/// </summary>
public static class SprkAndroidDataPath
{
	public const string PrefKey = "SprkOfflineDataPath";

	public sealed class VerificationReport
	{
		public string InputPath;
		public string ResolvedPatchRoot;
		public bool FolderExists;
		public int FoundBundleCount;
		public int ExpectedBundleCount;
		public readonly List<string> MissingFiles = new List<string>();
	}

	[Serializable]
	private class OfflineServerConfigMirror
	{
		public int schema_version = 1;
		public string bind_host = "127.0.0.1";
		public int port = 8080;
		public string server_host = "127.0.0.1:8080";
		public bool server_https = false;
		public string server_name = "Offline";
		public string login_server = "http://127.0.0.1:8080/";
		public string service_mode = "game";
		public bool offline_mode = true;
		public string tables_dir = "tables";
		public string assets_cdn_url = "http://127.0.0.1:8080/updates/assets/";
		public string local_patch_dir = "";
	}

	public static bool IsAndroid => Application.platform == RuntimePlatform.Android;

	/// <summary>Đường dẫn mặc định trên Android: `Application.persistentDataPath + "/sprk-client/"`.</summary>
	public static string GetDefaultPath()
	{
		return Application.persistentDataPath.TrimEnd('/', '\\') + "/sprk-client/";
	}

	/// <summary>Đọc đường dẫn data hiện hành từ `PlayerPrefs` (`SprkOfflineDataPath`).</summary>
	public static string GetConfiguredPath()
	{
		string saved = PlayerPrefs.GetString(PrefKey, string.Empty);
		if (string.IsNullOrWhiteSpace(saved))
		{
			return GetDefaultPath();
		}
		return NormalizeDirectoryPath(saved);
	}

	public static string NormalizeDirectoryPath(string rawPath)
	{
		if (string.IsNullOrWhiteSpace(rawPath))
		{
			return GetDefaultPath();
		}
		string normalized = rawPath.Trim().Replace('\\', '/');
		if (!normalized.EndsWith("/", StringComparison.Ordinal))
		{
			normalized += "/";
		}
		return normalized;
	}

	/// <summary>
	/// Lưu đường dẫn data vào `PlayerPrefs`, đồng bộ sang `server-offline.json` cho server Rust
	/// nội bộ và làm tươi `UnityCache` ngay lập tức.
	/// </summary>
	public static string SaveConfiguredPath(string rawPath)
	{
		string normalized = NormalizeDirectoryPath(rawPath);
		PlayerPrefs.SetString(PrefKey, normalized);
		PlayerPrefs.Save();

		if (IsAndroid)
		{
			string resolved = ResolvePatchRoot(normalized);
			SyncOfflineServerConfig(resolved);
			UnityCache.RefreshApplicationData();
		}
		return normalized;
	}

	/// <summary>
	/// Phân giải thư mục gốc chứa `Assetbundle/`, `TableData/`, `PatchInfo/` từ đường dẫn data trong Setting.
	/// Hỗ trợ cả 3 bố cục thư mục: đặt trực tiếp tại `<data>/Assetbundle`, `<data>/Documents/Patch/StandaloneWindows`,
	/// hoặc `<data>/King's Raid_Data/Documents/Patch/StandaloneWindows`.
	/// </summary>
	public static string ResolvePatchRoot(string configuredPath = null)
	{
		string root = (configuredPath ?? GetConfiguredPath()).Trim().TrimEnd('/', '\\');
		if (Directory.Exists(Path.Combine(root, "Assetbundle")))
		{
			return root;
		}
		string docPatch = Path.Combine(root, "Documents", "Patch", "StandaloneWindows");
		if (Directory.Exists(docPatch))
		{
			return docPatch;
		}
		string winPatch = Path.Combine(root, "King's Raid_Data", "Documents", "Patch", "StandaloneWindows");
		if (Directory.Exists(winPatch))
		{
			return winPatch;
		}
		// Tương thích sẵn với thư mục 5.8 GB của F3 trên thiết bị nếu thư mục mặc định `sprk-client/` chưa chép bundle.
		string legacyPatch = Path.Combine(Application.persistentDataPath, "Documents", "Patch", "StandaloneWindows");
		if (string.Equals(root, GetDefaultPath().TrimEnd('/', '\\'), StringComparison.Ordinal)
			&& Directory.Exists(Path.Combine(legacyPatch, "Assetbundle")))
		{
			return legacyPatch;
		}
		return root;
	}

	/// <summary>Ghép đường dẫn con (`Assetbundle/...`, `TableData`, `PatchInfo/patch.json`...) vào thư mục data đã chọn.</summary>
	public static string ResolveAssetPath(string subPath)
	{
		string patchRoot = ResolvePatchRoot();
		if (string.IsNullOrEmpty(subPath))
		{
			return patchRoot.Replace('/', Path.DirectorySeparatorChar).Replace('\\', Path.DirectorySeparatorChar);
		}
		string cleanSub = subPath.TrimStart('/', '\\');
		return Path.Combine(patchRoot, cleanSub)
			.Replace('/', Path.DirectorySeparatorChar)
			.Replace('\\', Path.DirectorySeparatorChar);
	}

	/// <summary>
	/// Kiểm tra thư mục data cho Nút Kiểm tra trong màn hình Setting (Việc 3):
	/// - Xác nhận thư mục tồn tại.
	/// - Đếm tổng số file bundle Android (`.unity3d`).
	/// - Kiểm tra các file cốt lõi (`Assetbundle/BundlePack.bin`, `Unity_2018/Shader.unity3d`,
	///   `TableData`, `TableJit`, `LocalizationJit`, `PlainAsset`) và đối chiếu danh sách bundle
	///   theo `PatchInfo/patch.json` (nếu có) để báo chính xác tên file thiếu.
	/// </summary>
	public static VerificationReport VerifyDirectory(string inputPath)
	{
		string normalized = NormalizeDirectoryPath(inputPath);
		string rawDir = normalized.TrimEnd('/', '\\');
		VerificationReport report = new VerificationReport
		{
			InputPath = normalized,
			FolderExists = Directory.Exists(rawDir),
		};
		if (!report.FolderExists)
		{
			return report;
		}

		string patchRoot = ResolvePatchRoot(normalized);
		report.ResolvedPatchRoot = patchRoot;

		string bundleDir = Path.Combine(patchRoot, "Assetbundle");
		if (!Directory.Exists(bundleDir))
		{
			report.MissingFiles.Add("Assetbundle/ (thư mục)");
		}
		else
		{
			try
			{
				report.FoundBundleCount = Directory.GetFiles(bundleDir, "*.unity3d", SearchOption.AllDirectories).Length;
			}
			catch (Exception)
			{
				report.FoundBundleCount = 0;
			}
		}

		// Kiểm tra các file chỉ mục & thư mục bắt buộc của bản Android
		string[] requiredFiles =
		{
			"Assetbundle/BundlePack.bin",
			"Assetbundle/Unity_2018/Shader.unity3d",
		};
		foreach (string rel in requiredFiles)
		{
			string full = Path.Combine(patchRoot, rel.Replace('/', Path.DirectorySeparatorChar));
			if (!File.Exists(full))
			{
				report.MissingFiles.Add(rel);
			}
		}

		string specFolder = (SystemOptionData.Spec == ESpecType.Low) ? "LowLargeSpec" : "HighAndMidSpec";
		string loginAtlasRel = "Assetbundle/" + specFolder + "/NguiAtlas_UI_Prefab_Login.unity3d";
		if (!File.Exists(Path.Combine(patchRoot, loginAtlasRel.Replace('/', Path.DirectorySeparatorChar))))
		{
			report.MissingFiles.Add(loginAtlasRel);
		}

		string[] requiredFolders =
		{
			"TableData",
			"TableJit",
			"LocalizationJit",
			"PlainAsset",
		};
		foreach (string dirName in requiredFolders)
		{
			if (!Directory.Exists(Path.Combine(patchRoot, dirName)))
			{
				report.MissingFiles.Add(dirName + "/ (thư mục)");
			}
		}

		// Nếu có `PatchInfo/patch.json` (hoặc `patch.json`), đối chiếu đầy đủ từng bundle theo cấu hình hiện tại
		string patchJsonPath = Path.Combine(patchRoot, "PatchInfo", "patch.json");
		if (!File.Exists(patchJsonPath))
		{
			patchJsonPath = Path.Combine(patchRoot, "patch.json");
		}
		if (File.Exists(patchJsonPath))
		{
			try
			{
				PatchInfo parsed = JsonMarshaler.Parse<PatchInfo>(File.ReadAllText(patchJsonPath, Encoding.UTF8));
				if (parsed != null && parsed.Archives != null && parsed.Archives.Count > 0)
				{
					PatchInfoData infoData = new PatchInfoData(parsed);
					ESpecType spec = (SystemOptionData.Spec == ESpecType.Undefine) ? ESpecType.Mid : SystemOptionData.Spec;
					infoData.FilterBySpec(spec);
					if (SingletonAuto<LocalizationManager>.isValidInstance)
					{
						infoData.FilterByLanguage(SingletonAuto<LocalizationManager>.instance.Language);
					}
					infoData.FilterByVideoSpec();

					Dictionary<string, AssetInfo> expected = infoData.GetAllAssetInfoDictionary();
					if (expected != null)
					{
						int expectedBundles = 0;
						foreach (KeyValuePair<string, AssetInfo> kv in expected)
						{
							string entry = kv.Key;
							if (string.IsNullOrEmpty(entry))
							{
								continue;
							}
							if (entry.EndsWith(".unity3d", StringComparison.OrdinalIgnoreCase))
							{
								expectedBundles++;
							}
							string full = Path.Combine(patchRoot, entry.TrimStart('/', '\\').Replace('/', Path.DirectorySeparatorChar));
							if (!File.Exists(full) && !report.MissingFiles.Contains(entry))
							{
								report.MissingFiles.Add(entry);
							}
						}
						report.ExpectedBundleCount = expectedBundles;
					}
				}
			}
			catch (Exception ex)
			{
				Debug.LogWarning("[SprkAndroidDataPath] Không phân tích được patch.json khi kiểm tra: " + ex.Message);
			}
		}

		return report;
	}

	private static void SyncOfflineServerConfig(string resolvedPatchRoot)
	{
		try
		{
			string cfgFile = Path.Combine(Application.persistentDataPath, "sprk-offline", "config", "server-offline.json");
			if (!File.Exists(cfgFile))
			{
				return;
			}
			OfflineServerConfigMirror cfg = JsonUtility.FromJson<OfflineServerConfigMirror>(File.ReadAllText(cfgFile, Encoding.UTF8))
				?? new OfflineServerConfigMirror();
			cfg.local_patch_dir = resolvedPatchRoot ?? string.Empty;
			cfg.assets_cdn_url = "http://127.0.0.1:8080/updates/assets/";
			// Không BOM: serde_json của server Rust từ chối BOM UTF-8 → start_server trả -2 (Stage I).
			File.WriteAllText(cfgFile, JsonUtility.ToJson(cfg, prettyPrint: true), new UTF8Encoding(false));
		}
		catch (Exception ex)
		{
			Debug.LogWarning("[SprkAndroidDataPath] Không đồng bộ được server-offline.json: " + ex.Message);
		}
	}
}
