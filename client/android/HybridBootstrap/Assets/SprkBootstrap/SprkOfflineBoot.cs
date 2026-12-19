using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Threading.Tasks;
using UnityEngine;
using UnityEngine.Networking;

/// <summary>
/// Quy trình khởi động Offline cho APK Android (Stage H — Việc 1):
///
/// Thứ tự bắt buộc trước khi bất kỳ code game nào chạy hoặc kết nối mạng:
///   1. Giải nén lần đầu từ `StreamingAssets` (nằm trong APK nén nên Rust `std::fs` không đọc
///      trực tiếp được) ra `Application.persistentDataPath`:
///        - `kingsraid.db` mẫu (từ `kingsraid-f3.db`): CHỈ copy khi mở app lần đầu chưa có file
///          `persistentDataPath/kingsraid.db`. Các lần mở sau đã có DB thì TUYỆT ĐỐI KHÔNG copy
///          lại để bảo toàn tiến độ người chơi (LUẬT CỨNG 6).
///        - `config/` (4 file) + `tables/` (37 file JSON, ~97 MB): giải nén ra
///          `persistentDataPath/sprk-offline/{config,tables}/` khi chưa có file marker
///          `.extracted-v1`.
///   2. Đồng bộ đường dẫn Data thống nhất từ `PlayerPrefs` (`SprkOfflineDataPath`, mặc định
///      `Application.persistentDataPath + "/sprk-client/"`) vào `server-offline.json`
///      (`local_patch_dir`) để Boot Script, AssetBundle Loader và màn hình Setting đều dùng
///      chung đúng 1 vị trí.
///   3. Khởi tạo vé đăng nhập tạm thời một lần trong RAM cho `AccountID = 1` qua SQLite nội bộ
///      của Android (đóng kết nối ngay trước khi mở Rust server; không lưu mật khẩu hay token cứng).
///   4. Gọi FFI `[DllImport("kr_server")] start_server(db_path, config_dir)`. Nếu mã trả về != 0
///      thì ghi log lỗi rõ ràng và DỪNG ở màn hình lỗi (không cho game chạy tiếp).
///   5. Khi thoát game (`OnApplicationQuit`), gọi `stop_server()` để dừng HTTP listener
///      `127.0.0.1:8080`, checkpoint SQLite WAL (`PRAGMA wal_checkpoint(TRUNCATE)`), đóng các
///      pool đọc/ghi và thu hồi Tokio runtime + luồng nền `kr-server-tokio`.
/// </summary>
public static class SprkOfflineBoot
{
    /// <summary>Khóa PlayerPrefs dùng chung thống nhất giữa Boot Script, AssetBundle Loader và màn Setting.</summary>
    public const string DataPathPrefKey = "SprkOfflineDataPath";

    /// <summary>Khóa trao đổi vé đăng nhập một lần trong RAM sang `SprkAccounts` cho `AccountID = 1`.</summary>
    public const string AutoLoginDomainKey = "SPRK_OFFLINE_AUTO_LOGIN";

    public const string LocalHostJsonUrl = "http://127.0.0.1:8080/host.json";

    private const string ExtractionMarkerName = ".extracted-v1";

    // Giao diện C-ABI FFI sang thư viện Rust `libkr_server.so` (Stage G).
    // Truyền mảng byte UTF-8 kết thúc bằng '\0' để an toàn tuyệt đối với mọi ký tự Unicode trên IL2CPP.
    [DllImport("kr_server", CallingConvention = CallingConvention.Cdecl)]
    private static extern int start_server(byte[] db_path, byte[] config_dir);

    [DllImport("kr_server", CallingConvention = CallingConvention.Cdecl)]
    private static extern int stop_server();

    // 4 file cấu hình sạch trong `Assets/StreamingAssets/config/` (không chứa thông tin Postgres / .env).
    private static readonly string[] ConfigFiles =
    {
        "client-update-public.pem",
        "mission-rule-gaps.json",
        "server-offline.json",
        "worker-runtime.json",
    };

    // Đủ 37 file JSON bảng tĩnh của server trong `Assets/StreamingAssets/tables/`.
    private static readonly string[] TableFiles =
    {
        "ArenaGuildRules.json",
        "ArenaGuildSupport.json",
        "ArenaShopCatalog.json",
        "AttendanceCalendars.json",
        "BattleRules.json",
        "BattleSupport.json",
        "CampaignDungeonTable.json",
        "ChallengeRaidSupport.json",
        "CostumeTicketRules.json",
        "CouponPool.json",
        "DispatchRewardBoxes.json",
        "DivinePunishmentSupport.json",
        "ExtensionRules.json",
        "ExtensionSupport.json",
        "HeroInnRecruitment.json",
        "HeroShopSupport.json",
        "HonorRewards.json",
        "InventorySupport.json",
        "ItemCodeToIndex.json",
        "ItemGroupStringPool.json",
        "ItemGroupTableResolved.json",
        "ItemRewardMetadata.json",
        "LiveRules.json",
        "LiveSupport.json",
        "MazeClearRewardTable.json",
        "MissionCompletionSupport.json",
        "MonsterArchiveSupport.json",
        "ProgressionSupport.json",
        "RewardStringPool.json",
        "RewardTable.json",
        "ServicesRules.json",
        "ServicesSupport.json",
        "SpecialShopRules.json",
        "TutorialStringPool.json",
        "TutorialSupport.json",
        "TutorialTable.json",
        "WorldBossSupport.json",
    };

    [Serializable]
    private class OfflineServerConfigJson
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
        // Giờ game = UTC + 7: sang ngày mới lúc 00:00 giờ Việt Nam.
        public int utc_offset_hours = 7;
        public string tables_dir = "tables";
        public string assets_cdn_url = "http://127.0.0.1:8080/updates/assets/";
        public string local_patch_dir = "";
    }

    public static bool ServerRunning { get; private set; }
    public static bool Failed { get; private set; }
    public static string FailureMessage { get; private set; }

    /// <summary>Giai đoạn khởi động nền cho game đọc (Prompt Landing Loading): db, server, ready, failed.</summary>
    public const string PhaseDomainKey = "SPRK_BOOT_PHASE";

    /// <summary>`Action` game gọi khi người chơi chạm Thử lại sau khi khởi động lỗi.</summary>
    public const string RetryDomainKey = "SPRK_BOOT_RETRY";

    /// <summary>`Action&lt;string&gt;` game gọi để ghi mốc thời gian vào `sprk-probe.txt`.</summary>
    public const string MarkDomainKey = "SPRK_BOOT_MARK";

    public const string PhaseDb = "db";
    public const string PhaseServer = "server";
    public const string PhaseReady = "ready";
    public const string PhaseFailed = "failed";

    private static bool ServerBusy;

    private static string PreparedPatchDir = string.Empty;

    /// <summary>Đường dẫn data mặc định: `Application.persistentDataPath + "/sprk-client/"`.</summary>
    public static string GetDefaultDataPath()
    {
        return Application.persistentDataPath.TrimEnd('/', '\\') + "/sprk-client/";
    }

    /// <summary>Đọc đường dẫn data thống nhất từ `PlayerPrefs` (mặc định `persistentDataPath/sprk-client/`).</summary>
    public static string GetConfiguredDataPath()
    {
        string saved = PlayerPrefs.GetString(DataPathPrefKey, string.Empty);
        if (string.IsNullOrWhiteSpace(saved))
        {
            return GetDefaultDataPath();
        }
        string normalized = saved.Trim().Replace('\\', '/');
        if (!normalized.EndsWith("/", StringComparison.Ordinal))
        {
            normalized += "/";
        }
        return normalized;
    }

    /// <summary>
    /// Phân giải thư mục gốc chứa dữ liệu Patch (`Assetbundle/`, `TableData/`, `PatchInfo/`, ...)
    /// từ đường dẫn data cấu hình trong Setting.
    /// </summary>
    public static string ResolvePatchDirectory(string configuredDataPath)
    {
        string root = (configuredDataPath ?? GetDefaultDataPath()).Trim().TrimEnd('/', '\\');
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
        string legacyPatch = Path.Combine(Application.persistentDataPath, "Documents", "Patch", "StandaloneWindows");
        if (!Directory.Exists(root) && Directory.Exists(Path.Combine(legacyPatch, "Assetbundle")))
        {
            return legacyPatch;
        }
        return root;
    }

    /// <summary>
    /// Phần 1 của khởi động offline, chạy TRƯỚC khi nạp code game và scene Login (Prompt Landing
    /// Loading): giải nén lần đầu `config/` + `tables/`, đồng bộ đường dẫn data, rồi các bước GHI vào
    /// thư mục Patch (asset và bảng mang theo APK) để landing không đọc file đang bị ghi đè.
    /// Phần DB/sao lưu/vé/server chạy song song với landing ở <see cref="ServerCoroutine"/>.
    /// </summary>
    public static IEnumerator PrepareCoroutine(Action<string> setStatus, Action<string, bool> log)
    {
        Failed = false;
        FailureMessage = null;

        if (Application.platform != RuntimePlatform.Android)
        {
            yield break;
        }

        string persistent = Application.persistentDataPath;
        string offlineRoot = Path.Combine(persistent, "sprk-offline");
        string configDir = Path.Combine(offlineRoot, "config");
        string tablesDir = Path.Combine(offlineRoot, "tables");
        string markerPath = Path.Combine(offlineRoot, ExtractionMarkerName);

        // Đảm bảo thư mục data mặc định (`persistentDataPath/sprk-client/`) luôn tồn tại sẵn.
        string configuredData = GetConfiguredDataPath();
        try
        {
            if (string.Equals(
                    configuredData.TrimEnd('/', '\\'),
                    GetDefaultDataPath().TrimEnd('/', '\\'),
                    StringComparison.Ordinal))
            {
                Directory.CreateDirectory(configuredData.TrimEnd('/', '\\'));
            }
        }
        catch (Exception e)
        {
            log("warn: could not pre-create default data dir: " + e.Message, false);
        }

        // --------------------------------------------------------------------
        // BƯỚC 1B: CHỈ COPY `config/` (4 file) + `tables/` (37 file JSON) LẦN ĐẦU
        // Nhận biết qua file marker `.extracted-v1` kèm kiểm tra file cốt lõi tồn tại.
        // --------------------------------------------------------------------
        bool staticReady = File.Exists(markerPath)
            && File.Exists(Path.Combine(configDir, "server-offline.json"))
            && File.Exists(Path.Combine(tablesDir, "BattleSupport.json"))
            && File.Exists(Path.Combine(tablesDir, "WorldBossSupport.json"));

        if (!staticReady)
        {
            Directory.CreateDirectory(configDir);
            Directory.CreateDirectory(tablesDir);

            var jobs = new List<(string relSrc, string absDst)>();
            foreach (var f in ConfigFiles)
            {
                jobs.Add(("config/" + f, Path.Combine(configDir, f)));
            }
            foreach (var f in TableFiles)
            {
                jobs.Add(("tables/" + f, Path.Combine(tablesDir, f)));
            }

            const int batchSize = 8;
            int completed = 0;
            for (int i = 0; i < jobs.Count; i += batchSize)
            {
                var batch = jobs.Skip(i).Take(batchSize).ToList();
                setStatus?.Invoke($"Đang giải nén dữ liệu tĩnh ({completed}/{jobs.Count})…");
                var active = new List<(string relSrc, string absDst, UnityWebRequest req)>();
                foreach (var item in batch)
                {
                    string url = StreamingUrl(item.relSrc);
                    var req = UnityWebRequest.Get(url);
                    req.SendWebRequest();
                    active.Add((item.relSrc, item.absDst, req));
                }
                while (active.Any(a => !a.req.isDone))
                {
                    yield return null;
                }
                foreach (var a in active)
                {
                    try
                    {
                        if (a.req.result != UnityWebRequest.Result.Success || a.req.downloadHandler.data == null)
                        {
                            Fail($"Lỗi giải nén StreamingAssets/{a.relSrc}: {a.req.error}", log);
                            foreach (var rest in active) rest.req.Dispose();
                            yield break;
                        }
                        File.WriteAllBytes(a.absDst, a.req.downloadHandler.data);
                        completed++;
                    }
                    catch (Exception e)
                    {
                        Fail($"Lỗi ghi file {a.absDst}: {e.Message}", log);
                        foreach (var rest in active) rest.req.Dispose();
                        yield break;
                    }
                    finally
                    {
                        a.req.Dispose();
                    }
                }
            }

            try
            {
                File.WriteAllText(markerPath, "schema=1\nfiles=" + completed + "\n", Encoding.UTF8);
                log($"extracted {completed} static files (4 config + 37 tables) to {offlineRoot}", false);
            }
            catch (Exception e)
            {
                Fail("Không ghi được file marker giải nén: " + e.Message, log);
                yield break;
            }
        }
        else
        {
            log("static config + 37 JSON tables already extracted (marker present)", false);
        }

        // --------------------------------------------------------------------
        // BƯỚC 2: ĐỒNG BỘ ĐƯỜNG DẪN DATA THỐNG NHẤT VÀO `server-offline.json`
        // Đảm bảo Rust server (`local_patch_dir`), AssetBundle Loader và màn Setting
        // đều trỏ cùng một thư mục data của người chơi.
        // --------------------------------------------------------------------
        string resolvedPatchDir = ResolvePatchDirectory(configuredData);
        UpdateOfflineServerConfig(Path.Combine(configDir, "server-offline.json"), resolvedPatchDir, log);

        // --------------------------------------------------------------------
        // BƯỚC 2B: ASSET MANG THEO APK (Prompt Nút Ngủ màn hình)
        // APK offline không nhận phiên bản asset mới qua mạng, nên vài bundle SPRK đã sửa
        // (atlas Battle4 có nút ngủ) đi kèm APK trong `StreamingAssets/sprk/patch/` với
        // danh sách `patch-assets.txt` (đường dẫn, kích thước, sha256). Bản trên máy khác
        // bản trong APK thì ghi đè đúng file đó; DB người chơi và các file Patch khác giữ nguyên.
        // Lỗi ở bước này chỉ ghi log, không chặn vào game.
        // --------------------------------------------------------------------
        float patchCheckStart = Time.realtimeSinceStartup;
        yield return ApplyBundledPatchAssets(resolvedPatchDir, setStatus, log);
        log($"mark: patch assets checked (sha256) in {(Time.realtimeSinceStartup - patchCheckStart) * 1000f:F0} ms", false);

        // --------------------------------------------------------------------
        // BƯỚC 2C: BẢNG MANG THEO APK (Prompt Trang phục Frey 1)
        // Cài đè APK giữ nguyên bảng trên máy (bảng server chỉ giải nén lần đầu, TableJit /
        // LocalizationJit không đến từ APK), nên APK mang các file bảng đã đổi trong
        // `StreamingAssets/sprk/table-update/` + `tables/`, danh sách `table-update.txt` có số
        // phiên bản tăng dần. Chỉ khi phiên bản trong APK lớn hơn phiên bản máy đã áp dụng mới
        // sao lưu file cũ rồi ghi đè đúng các file đó (APK cũ không ghi ngược bảng mới).
        // Chạy trước `start_server` để server nạp bảng mới. Lỗi chỉ ghi log, không chặn vào game.
        // --------------------------------------------------------------------
        float tableUpdateStart = Time.realtimeSinceStartup;
        yield return ApplyBundledTableUpdate(resolvedPatchDir, tablesDir, offlineRoot, setStatus, log);
        log($"mark: table update checked in {(Time.realtimeSinceStartup - tableUpdateStart) * 1000f:F0} ms", false);
        PreparedPatchDir = resolvedPatchDir;
    }

    /// <summary>
    /// Phần 2 của khởi động offline, chạy NỀN trong lúc bootstrap nạp code game và landing đã hiện:
    /// DB (copy lần đầu, sao lưu/khôi phục, vé đăng nhập) → server Rust. Trạng thái đi sang game qua
    /// `AppDomain` <see cref="PhaseDomainKey"/> (`db` → `server` → `ready` | `failed`); game chặn
    /// state đăng nhập đầu tiên cần server cho tới `ready`. Gọi lại khi `failed` để thử lại: không tạo
    /// server trùng (<see cref="ServerRunning"/> và Rust đều từ chối mở lần hai).
    /// </summary>
    public static IEnumerator ServerCoroutine(Action<string, bool> log)
    {
        if (ServerBusy)
        {
            yield break;
        }
        ServerBusy = true;
        Failed = false;
        FailureMessage = null;
        SetPhase(PhaseDb, log);
        IEnumerator steps = ServerSteps(log);
        while (true)
        {
            object current;
            try
            {
                if (!steps.MoveNext())
                {
                    break;
                }
                current = steps.Current;
            }
            catch (Exception e)
            {
                Fail("Lỗi khởi động DB/server: " + e.GetType().Name + ": " + e.Message, log);
                break;
            }
            yield return current;
        }
        ServerBusy = false;
        SetPhase(Failed || !ServerRunning ? PhaseFailed : PhaseReady, log);
    }

    /// <summary>`true` khi có thể gọi lại <see cref="ServerCoroutine"/> (lần trước đã lỗi và đã dừng).</summary>
    public static bool CanRetry => !ServerBusy && !ServerRunning && CurrentPhase == PhaseFailed;

    public static string CurrentPhase => AppDomain.CurrentDomain.GetData(PhaseDomainKey) as string;

    private static void SetPhase(string phase, Action<string, bool> log)
    {
        AppDomain.CurrentDomain.SetData(PhaseDomainKey, phase);
        log?.Invoke("mark: phase " + phase, false);
    }

    private static IEnumerator ServerSteps(Action<string, bool> log)
    {
        string persistent = Application.persistentDataPath;
        string dbPath = Path.Combine(persistent, "kingsraid.db");
        string configDir = Path.Combine(persistent, "sprk-offline", "config");

        // --------------------------------------------------------------------
        // BƯỚC 1A: CHỈ COPY DATABASE MẪU KHI MỞ APP LẦN ĐẦU (LUẬT CỨNG 6)
        // Kiểm tra trực tiếp sự tồn tại và kích thước > 0 của `kingsraid.db` tại
        // `persistentDataPath`. Tuyệt đối không gắn chung với việc cập nhật bảng tĩnh
        // để không bao giờ ghi đè làm mất tiến độ chơi của người dùng ở các lần mở sau.
        // --------------------------------------------------------------------
        bool dbExists = File.Exists(dbPath) && new FileInfo(dbPath).Length > 0;
        if (!dbExists)
        {
            log("first launch: copying template kingsraid.db to " + dbPath, false);
            byte[] dbBytes = null;
            string dbErr = null;
            yield return ReadStreamingFile("kingsraid.db", (b, err) => { dbBytes = b; dbErr = err; });
            if (dbBytes == null || dbBytes.Length == 0)
            {
                Fail("Không đọc được kingsraid.db mẫu từ StreamingAssets: " + (dbErr ?? "empty"), log);
                yield break;
            }
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(dbPath));
                string tmpDb = dbPath + ".tmp";
                File.WriteAllBytes(tmpDb, dbBytes);
                if (File.Exists(dbPath))
                {
                    File.Delete(dbPath);
                }
                File.Move(tmpDb, dbPath);
                log($"copied template kingsraid.db ({dbBytes.Length} bytes)", false);
            }
            catch (Exception e)
            {
                Fail("Không ghi được kingsraid.db ra persistentDataPath: " + e.Message, log);
                yield break;
            }
        }
        else
        {
            log($"existing player DB preserved ({new FileInfo(dbPath).Length} bytes): {dbPath}", false);
        }

        // --------------------------------------------------------------------
        // BƯỚC 1A+: SAO LƯU / KHÔI PHỤC TRƯỚC KHI BẤT KỲ AI MỞ DB (Prompt Hero Info 2)
        // Chạy trước Bước 3 (SQLite Android cấp vé) và Bước 4 (server Rust mở DB + migration):
        // áp dụng lịch khôi phục nếu có, nếu không thì sao lưu `auto` khi đổi phiên bản APK.
        // Lỗi sao lưu không chặn vào game; DB gốc không bị ghi đè. Máy mới vừa copy DB mẫu thì bỏ qua.
        // --------------------------------------------------------------------
        SprkOfflineBackup.RunBootMaintenance(dbPath, freshTemplate: !dbExists, null, log);
        log("mark: db ready (backup api registered)", false);

        // --------------------------------------------------------------------
        // BƯỚC 3: CHUẨN BỊ VÉ AUTO-LOGIN TẠM THỜI CHO `AccountID = 1`
        // Thực hiện trước `start_server` và đóng kết nối SQLite ngay lập tức để không
        // tranh chấp khóa ghi với pool SQLite WAL của Rust.
        // --------------------------------------------------------------------
        PrepareAccount1EphemeralTicket(dbPath, log);

        // --------------------------------------------------------------------
        // BƯỚC 4: KHỞI ĐỘNG SERVER RUST NỘI BỘ (`start_server(db_path, config_dir)`)
        // Chạy trên luồng phụ trong lúc chờ nạp 37 bảng JSON và bind `127.0.0.1:8080`.
        // Nếu mã trả về != 0: DỪNG hẳn ở màn hình lỗi, không vào game.
        // --------------------------------------------------------------------
        if (!ServerRunning)
        {
            SetPhase(PhaseServer, log);
            byte[] dbUtf8 = Utf8Z(dbPath);
            byte[] cfgUtf8 = Utf8Z(configDir);
            var startTask = Task.Run(() =>
            {
                try
                {
                    return (rc: start_server(dbUtf8, cfgUtf8), err: (string)null);
                }
                catch (Exception ex)
                {
                    return (rc: -500, err: ex.GetType().Name + ": " + ex.Message);
                }
            });

            while (!startTask.IsCompleted)
            {
                yield return null;
            }

            var (rc, dllErr) = startTask.Result;
            if (rc != 0)
            {
                string detail = dllErr != null ? $" ({dllErr})" : string.Empty;
                Fail($"start_server(db_path, config_dir) thất bại với mã lỗi {rc}{detail}.\nDB: {dbPath}\nConfig: {configDir}", log);
                yield break;
            }
            ServerRunning = true;
            log($"start_server OK (rc=0) listening on 127.0.0.1:8080 (patchDir={PreparedPatchDir})", false);
        }
    }

    /// <summary>
    /// Dừng sạch server Rust nội bộ khi thoát game (`OnApplicationQuit`):
    /// - Dừng HTTP listener `127.0.0.1:8080`.
    /// - Đóng pool đọc SQLite, chạy `PRAGMA wal_checkpoint(TRUNCATE)` dồn dữ liệu `-wal`
    ///   xuống `kingsraid.db` chính, rồi đóng pool ghi.
    /// - Hủy các task nền Tokio và `join()` luồng `kr-server-tokio`.
    /// </summary>
    public static void StopEmbeddedServer(Action<string, bool> log = null)
    {
        if (Application.platform != RuntimePlatform.Android || !ServerRunning)
        {
            return;
        }
        ServerRunning = false;
        try
        {
            int rc = stop_server();
            log?.Invoke($"stop_server completed with rc={rc}", rc != 0);
        }
        catch (Exception e)
        {
            log?.Invoke("stop_server exception: " + e.Message, true);
        }
    }

    private static void UpdateOfflineServerConfig(string configFile, string resolvedPatchDir, Action<string, bool> log)
    {
        try
        {
            OfflineServerConfigJson cfg = null;
            if (File.Exists(configFile))
            {
                cfg = JsonUtility.FromJson<OfflineServerConfigJson>(File.ReadAllText(configFile, Encoding.UTF8));
            }
            cfg ??= new OfflineServerConfigJson();
            cfg.bind_host = "127.0.0.1";
            cfg.port = 8080;
            cfg.server_host = "127.0.0.1:8080";
            cfg.server_https = false;
            cfg.server_name = "Offline";
            cfg.login_server = "http://127.0.0.1:8080/";
            cfg.service_mode = "game";
            cfg.offline_mode = true;
            cfg.tables_dir = "tables";
            // Bài học F3: luôn trỏ về `/updates/assets/` nội bộ, tuyệt đối không để trống rơi về `/cdn/`.
            cfg.assets_cdn_url = "http://127.0.0.1:8080/updates/assets/";
            cfg.local_patch_dir = resolvedPatchDir ?? string.Empty;
            // Không BOM: serde_json của server Rust từ chối BOM UTF-8 → start_server trả -2 (Stage I).
            File.WriteAllText(configFile, JsonUtility.ToJson(cfg, prettyPrint: true), new UTF8Encoding(false));
        }
        catch (Exception e)
        {
            log("warn: could not update local_patch_dir in server-offline.json: " + e.Message, false);
        }
    }

    private static void InsertTicket(AndroidJavaObject db, string tokenHash, string loginId, string kind, long expiresAt)
    {
        using var stmt = db.Call<AndroidJavaObject>(
            "compileStatement",
            "INSERT INTO auth_tickets(token_hash, login_id, kind, expires_at) VALUES (?, ?, ?, ?)");
        try
        {
            stmt.Call("bindString", 1, tokenHash);
            stmt.Call("bindString", 2, loginId);
            stmt.Call("bindString", 3, kind);
            stmt.Call("bindLong", 4, expiresAt);
            stmt.Call<long>("executeInsert");
        }
        finally
        {
            stmt.Call("close");
        }
    }

    private static void PrepareAccount1EphemeralTicket(string dbPath, Action<string, bool> log)
    {
        try
        {
            using var sqliteClass = new AndroidJavaClass("android.database.sqlite.SQLiteDatabase");
            int openReadWrite = sqliteClass.GetStatic<int>("OPEN_READWRITE");
            using var db = sqliteClass.CallStatic<AndroidJavaObject>("openDatabase", dbPath, null, openReadWrite);
            if (db == null)
            {
                return;
            }
            try
            {
                string loginId = null;
                using (var cursor = db.Call<AndroidJavaObject>(
                    "rawQuery",
                    "SELECT login_id FROM accounts WHERE account_id = 1 AND is_banned = 0 LIMIT 1",
                    null))
                {
                    if (cursor != null && cursor.Call<bool>("moveToFirst"))
                    {
                        loginId = cursor.Call<string>("getString", 0);
                    }
                }

                if (string.IsNullOrEmpty(loginId))
                {
                    log("AccountID=1 not present in DB yet; client will auto-register AccountID=1 on login", false);
                    AppDomain.CurrentDomain.SetData(AutoLoginDomainKey, "REGISTER_ACCOUNT_1");
                    return;
                }

                string accessToken = RandomHex(32);
                string refreshToken = RandomHex(32);
                long now = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
                long accessExp = now + 86400L;
                long refreshExp = now + 30L * 86400L;

                // JNI không chuyển được `object[]` của C# sang `Object[]` của Java ("Unknown signature
                // for type 'System.Object'"), nên dùng SQLiteStatement với bindString/bindLong có kiểu rõ ràng.
                using (var del = db.Call<AndroidJavaObject>("compileStatement", "DELETE FROM auth_tickets WHERE expires_at <= ?"))
                {
                    del.Call("bindLong", 1, now);
                    del.Call<int>("executeUpdateDelete");
                    del.Call("close");
                }
                InsertTicket(db, Sha256Hex(accessToken), loginId, "access", accessExp);
                InsertTicket(db, Sha256Hex(refreshToken), loginId, "refresh", refreshExp);

                // Lưu trong RAM của tiến trình hiện tại, không bao giờ ghi token ra đĩa hay log.
                AppDomain.CurrentDomain.SetData(AutoLoginDomainKey, $"1|{loginId}|{accessToken}|{refreshToken}");
                log("prepared ephemeral in-memory session for AccountID=1 ([ĐÃ ẨN — NHẠY CẢM])", false);
            }
            finally
            {
                db.Call("close");
            }
        }
        catch (Exception e)
        {
            log("warn: could not pre-mint AccountID=1 ticket via Android SQLite: " + e.Message, false);
        }
    }

    /// <summary>Tên danh sách asset mang theo APK trong `StreamingAssets/sprk/` (SprkAndroidBuild.StagePatchAssets).</summary>
    public const string PatchAssetsList = "sprk/patch-assets.txt";

    /// <summary>
    /// Chép các asset mang theo APK vào thư mục Patch khi bản trên máy khác bản trong APK
    /// (so kích thước + sha256). Ghi ra file tạm rồi thay thế, không đụng file nào khác.
    /// </summary>
    private static IEnumerator ApplyBundledPatchAssets(string patchDir, Action<string> setStatus, Action<string, bool> log)
    {
        if (string.IsNullOrEmpty(patchDir) || !Directory.Exists(Path.Combine(patchDir, "Assetbundle")))
        {
            log("bundled patch assets: no Assetbundle/ in " + patchDir + "; skipped", false);
            yield break;
        }
        byte[] listBytes = null;
        string listErr = null;
        yield return ReadStreamingFile(PatchAssetsList, (b, err) => { listBytes = b; listErr = err; });
        if (listBytes == null)
        {
            log("bundled patch assets: no list (" + listErr + ")", false);
            yield break;
        }
        foreach (string raw in Encoding.UTF8.GetString(listBytes).Split('\n'))
        {
            string[] parts = raw.Trim().Split('\t');
            if (parts.Length != 3 || !long.TryParse(parts[1], out long size))
            {
                continue;
            }
            string rel = parts[0];
            string sha = parts[2].ToLowerInvariant();
            if (rel.Length == 0 || rel.StartsWith("/") || rel.Contains("..") || rel.Contains("\\"))
            {
                log("bundled patch assets: bad path " + rel, true);
                continue;
            }
            string dest = Path.Combine(patchDir, rel.Replace('/', Path.DirectorySeparatorChar));
            try
            {
                var info = new FileInfo(dest);
                if (info.Exists && info.Length == size && Sha256File(dest) == sha)
                {
                    log("bundled patch asset up to date: " + rel, false);
                    continue;
                }
            }
            catch (Exception e)
            {
                log("bundled patch asset check " + rel + ": " + e.Message, false);
            }
            setStatus?.Invoke("Đang cập nhật dữ liệu trận đấu…");
            byte[] bytes = null;
            string err = null;
            yield return ReadStreamingFile("sprk/patch/" + rel, (b, e) => { bytes = b; err = e; });
            if (bytes == null || bytes.Length != size || Sha256Hex(bytes) != sha)
            {
                log("bundled patch asset " + rel + " unreadable or corrupt in APK (" + (err ?? "hash") + ")", true);
                continue;
            }
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(dest));
                string tmp = dest + ".sprk-tmp";
                File.WriteAllBytes(tmp, bytes);
                if (File.Exists(dest))
                {
                    File.Delete(dest);
                }
                File.Move(tmp, dest);
                log($"bundled patch asset installed: {rel} ({size} bytes)", false);
            }
            catch (Exception e)
            {
                log("bundled patch asset " + rel + " not written: " + e.Message, true);
            }
        }
    }

    /// <summary>Danh sách bảng mang theo APK (SprkAndroidBuild.StageTableUpdate).</summary>
    public const string TableUpdateList = "sprk/table-update.txt";

    /// <summary>Phiên bản bảng máy đã áp dụng xong, trong `persistentDataPath/sprk-offline/`.</summary>
    private const string TableUpdateMarkerName = ".table-update-version";

    /// <summary>Thư mục sao lưu file bảng cũ trước khi ghi đè (giữ 2 lần gần nhất).</summary>
    private const string TableBackupDirName = "table-backups";

    private const int TableBackupsKept = 2;

    /// <summary>
    /// Ghi đè các file bảng mang theo APK khi phiên bản trong APK lớn hơn phiên bản máy đã áp dụng:
    /// `patch` → thư mục Patch (TableJit / LocalizationJit / SPRK-Native*.json),
    /// `server` → `sprk-offline/tables/`. File trên máy đã đúng (kích thước + sha256) thì giữ nguyên;
    /// file khác thì sao lưu vào `sprk-offline/table-backups/` rồi ghi file tạm và thay thế.
    /// Chỉ ghi số phiên bản khi mọi file đều xong; lỗi ghi log rõ từng file và lần mở sau thử lại.
    /// Không đụng DB, bản sao lưu DB hay file Patch nào khác.
    /// </summary>
    private static IEnumerator ApplyBundledTableUpdate(string patchDir, string tablesDir, string offlineRoot,
        Action<string> setStatus, Action<string, bool> log)
    {
        byte[] listBytes = null;
        string listErr = null;
        yield return ReadStreamingFile(TableUpdateList, (b, err) => { listBytes = b; listErr = err; });
        if (listBytes == null)
        {
            log("table update: no list in APK (" + listErr + "); skipped", false);
            yield break;
        }

        int apkVersion = -1;
        var entries = new List<(string root, string rel, long size, string sha)>();
        foreach (string raw in Encoding.UTF8.GetString(listBytes).Split('\n'))
        {
            string[] parts = raw.Trim().Split('\t');
            if (parts.Length == 2 && parts[0] == "version" && int.TryParse(parts[1], out int v))
            {
                apkVersion = v;
                continue;
            }
            if (parts.Length != 4 || (parts[0] != "patch" && parts[0] != "server") || !long.TryParse(parts[2], out long size))
            {
                continue;
            }
            string rel = parts[1];
            if (rel.Length == 0 || rel.StartsWith("/") || rel.Contains("..") || rel.Contains("\\")
                || (parts[0] == "server" && rel.Contains("/")))
            {
                log("[SPRK-TABLES] table update: bad path " + parts[0] + "/" + rel + "; skipped", true);
                continue;
            }
            entries.Add((parts[0], rel, size, parts[3].ToLowerInvariant()));
        }
        if (apkVersion <= 0 || entries.Count == 0)
        {
            log("[SPRK-TABLES] table update: list has no version or files; skipped", true);
            yield break;
        }

        string markerPath = Path.Combine(offlineRoot, TableUpdateMarkerName);
        int deviceVersion = 0;
        try
        {
            if (File.Exists(markerPath))
            {
                int.TryParse(File.ReadAllText(markerPath).Trim(), out deviceVersion);
            }
        }
        catch (Exception e)
        {
            log("table update: could not read " + markerPath + ": " + e.Message, false);
        }
        if (apkVersion <= deviceVersion)
        {
            log($"table update: APK v{apkVersion} <= device v{deviceVersion}; tables kept", false);
            yield break;
        }

        // Thư mục Patch phải có sẵn dữ liệu game (TableJit + LocalizationJit); chưa có thì
        // không ghi lẻ vài file vào thư mục trống, để lần mở sau (khi đã chép dữ liệu) áp dụng.
        bool patchReady = !string.IsNullOrEmpty(patchDir)
            && Directory.Exists(Path.Combine(patchDir, "TableJit"))
            && Directory.Exists(Path.Combine(patchDir, "LocalizationJit"));

        log($"table update: applying APK v{apkVersion} over device v{deviceVersion} ({entries.Count} files, patchDir={patchDir})", false);
        string backupDir = Path.Combine(offlineRoot, TableBackupDirName,
            $"v{deviceVersion}-to-v{apkVersion}-{DateTime.Now:yyyyMMdd-HHmmss}");
        var failed = new List<string>();
        int written = 0, current = 0, backedUp = 0;
        foreach (var entry in entries)
        {
            string label = entry.root + "/" + entry.rel;
            if (entry.root == "patch" && !patchReady)
            {
                failed.Add(label);
                log("[SPRK-TABLES] table update " + label + ": no TableJit/LocalizationJit in " + patchDir + "; not written", true);
                continue;
            }
            string baseDir = entry.root == "patch" ? patchDir : tablesDir;
            string dest = Path.Combine(baseDir, entry.rel.Replace('/', Path.DirectorySeparatorChar));
            bool exists = false;
            try
            {
                var info = new FileInfo(dest);
                exists = info.Exists;
                if (exists && info.Length == entry.size && Sha256File(dest) == entry.sha)
                {
                    current++;
                    continue;
                }
            }
            catch (Exception e)
            {
                log("table update check " + label + ": " + e.Message, false);
            }

            setStatus?.Invoke("Đang cập nhật bảng dữ liệu…");
            byte[] bytes = null;
            string err = null;
            string source = entry.root == "patch" ? "sprk/table-update/patch/" + entry.rel : "tables/" + entry.rel;
            yield return ReadStreamingFile(source, (b, e) => { bytes = b; err = e; });
            if (bytes == null || bytes.Length != entry.size || Sha256Hex(bytes) != entry.sha)
            {
                failed.Add(label);
                log("[SPRK-TABLES] table update " + label + ": unreadable or corrupt in APK (" + (err ?? "size/hash") + "); not written", true);
                continue;
            }

            if (exists)
            {
                try
                {
                    string backup = Path.Combine(backupDir, entry.root, entry.rel.Replace('/', Path.DirectorySeparatorChar));
                    Directory.CreateDirectory(Path.GetDirectoryName(backup));
                    File.Copy(dest, backup, true);
                    backedUp++;
                }
                catch (Exception e)
                {
                    // Không có bản sao lưu thì không ghi đè.
                    failed.Add(label);
                    log("[SPRK-TABLES] table update " + label + ": backup failed (" + e.Message + "); not written", true);
                    continue;
                }
            }

            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(dest));
                string tmp = dest + ".sprk-tmp";
                File.WriteAllBytes(tmp, bytes);
                if (File.Exists(dest))
                {
                    File.Delete(dest);
                }
                File.Move(tmp, dest);
                written++;
                log($"table update installed: {label} ({entry.size} bytes)", false);
            }
            catch (Exception e)
            {
                failed.Add(label);
                log("[SPRK-TABLES] table update " + label + ": write failed (" + e.Message + ")", true);
            }
        }

        if (failed.Count > 0)
        {
            log($"[SPRK-TABLES] table update v{apkVersion}: {failed.Count} file(s) failed ({string.Join(", ", failed)}); " +
                $"device stays v{deviceVersion}, retried next launch. written={written} current={current} backups={backedUp} in {backupDir}", true);
            yield break;
        }
        try
        {
            string tmpMarker = markerPath + ".tmp";
            File.WriteAllText(tmpMarker, apkVersion + "\n", Encoding.UTF8);
            if (File.Exists(markerPath))
            {
                File.Delete(markerPath);
            }
            File.Move(tmpMarker, markerPath);
            log($"table update v{apkVersion} applied: written={written} current={current} backups={backedUp}" +
                (backedUp > 0 ? " in " + backupDir : string.Empty), false);
        }
        catch (Exception e)
        {
            log("[SPRK-TABLES] table update: could not write " + markerPath + ": " + e.Message, true);
        }
        PruneTableBackups(Path.Combine(offlineRoot, TableBackupDirName), log);
    }

    /// <summary>Giữ lại <see cref="TableBackupsKept"/> thư mục sao lưu bảng mới nhất.</summary>
    private static void PruneTableBackups(string root, Action<string, bool> log)
    {
        try
        {
            if (!Directory.Exists(root))
            {
                return;
            }
            // Tên thư mục kết thúc bằng thời điểm `yyyyMMdd-HHmmss`: sắp theo đó, mới nhất trước.
            var old = new DirectoryInfo(root).GetDirectories()
                .OrderByDescending(d => d.Name.Length >= 15 ? d.Name.Substring(d.Name.Length - 15) : string.Empty, StringComparer.Ordinal)
                .Skip(TableBackupsKept)
                .ToList();
            foreach (var dir in old)
            {
                dir.Delete(true);
                log("table backup pruned: " + dir.Name, false);
            }
        }
        catch (Exception e)
        {
            log("table backup prune: " + e.Message, false);
        }
    }

    private static string Sha256File(string path)
    {
        using var sha = SHA256.Create();
        using var stream = File.OpenRead(path);
        return Hex(sha.ComputeHash(stream));
    }

    private static string Sha256Hex(byte[] bytes)
    {
        using var sha = SHA256.Create();
        return Hex(sha.ComputeHash(bytes));
    }

    private static string Hex(byte[] hash)
    {
        var sb = new StringBuilder(hash.Length * 2);
        foreach (byte b in hash) sb.Append(b.ToString("x2"));
        return sb.ToString();
    }

    private static string StreamingUrl(string relativePath)
    {
        string url = Path.Combine(Application.streamingAssetsPath, relativePath).Replace('\\', '/');
        if (!url.Contains("://"))
        {
            url = "file://" + url;
        }
        return url;
    }

    private static IEnumerator ReadStreamingFile(string relativePath, Action<byte[], string> done)
    {
        using var req = UnityWebRequest.Get(StreamingUrl(relativePath));
        yield return req.SendWebRequest();
        if (req.result == UnityWebRequest.Result.Success && req.downloadHandler.data != null)
        {
            done(req.downloadHandler.data, null);
        }
        else
        {
            done(null, req.error);
        }
    }

    private static void Fail(string message, Action<string, bool> log)
    {
        Failed = true;
        FailureMessage = message;
        log("[SPRK-OFFLINE] " + message, true);
    }

    private static byte[] Utf8Z(string text)
    {
        int len = Encoding.UTF8.GetByteCount(text);
        byte[] buf = new byte[len + 1];
        Encoding.UTF8.GetBytes(text, 0, text.Length, buf, 0);
        buf[len] = 0;
        return buf;
    }

    private static string RandomHex(int byteCount)
    {
        byte[] bytes = new byte[byteCount];
        using (var rng = RandomNumberGenerator.Create())
        {
            rng.GetBytes(bytes);
        }
        var sb = new StringBuilder(byteCount * 2);
        foreach (byte b in bytes)
        {
            sb.Append(b.ToString("x2"));
        }
        return sb.ToString();
    }

    private static string Sha256Hex(string input)
    {
        using var sha = SHA256.Create();
        byte[] hash = sha.ComputeHash(Encoding.UTF8.GetBytes(input));
        var sb = new StringBuilder(64);
        foreach (byte b in hash)
        {
            sb.Append(b.ToString("x2"));
        }
        return sb.ToString();
    }
}
