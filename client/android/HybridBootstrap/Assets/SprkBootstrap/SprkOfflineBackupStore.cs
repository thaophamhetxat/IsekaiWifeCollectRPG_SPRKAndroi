using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;

/// <summary>
/// Thao tác SQLite cần cho sao lưu, tách riêng để logic file test được trên PC.
/// Chỉ dùng khi KHÔNG có ai khác đang mở file (lúc boot, trước `start_server`), hoặc trên
/// file sao lưu riêng (khác file DB server đang giữ).
/// </summary>
public interface ISprkSqliteOps
{
    /// <summary>`PRAGMA wal_checkpoint(TRUNCATE)` để dồn `-wal` vào file DB chính.</summary>
    bool Checkpoint(string dbPath, out string error);

    /// <summary>`PRAGMA quick_check` == "ok", kèm `MAX(version)` của `_sqlx_migrations` (0 nếu không có).</summary>
    bool QuickCheck(string dbPath, out long migration, out string error);
}

/// <summary>
/// Kho sao lưu `kingsraid.db` trong `persistentDataPath/sprk-backups/`.
///
/// Tên file: `kr-&lt;auto|manual|prerestore&gt;-&lt;yyyyMMdd-HHmmss&gt;-v&lt;apkVersion&gt;-m&lt;migration&gt;.db`.
/// - Ghi tạm `*.partial`, `quick_check` đạt mới đổi tên thành tên chính thức; `*.partial` cũ dọn lúc boot.
/// - Xoay vòng (Prompt Fix Cài đặt): giữ 1 bản `manual` mới nhất và 2 bản tự động mới nhất
///   (`auto` + `prerestore` tính chung). Chỉ dọn SAU khi bản mới đã ghi xong; bản đang hẹn khôi phục
///   không bao giờ bị dọn; DB gốc không bao giờ bị xóa.
/// - Khôi phục theo kiểu đặt lịch: `restore-pending.json`, áp dụng ở lần boot sau trước khi server mở DB.
/// </summary>
public sealed class SprkOfflineBackupStore
{
    public const string FolderName = "sprk-backups";
    public const string KindAuto = "auto";
    public const string KindManual = "manual";
    public const string KindPreRestore = "prerestore";
    /// <summary>Số bản tự động giữ lại (`auto` và `prerestore` tính chung).</summary>
    public const int AutoKeep = 2;
    /// <summary>Số bản sao lưu tay giữ lại: bản mới ghi xong thay bản cũ.</summary>
    public const int ManualKeep = 1;

    private const string PartialSuffix = ".partial";
    private const string PendingFileName = "restore-pending.json";
    private const string LastAutoFileName = ".last-auto";
    private const string LastEventFileName = ".last-event";

    private static readonly Regex NamePattern = new Regex(
        @"^kr-(auto|manual|prerestore)-(\d{8}-\d{6})-v(.+)-m(\d+)\.db$",
        RegexOptions.CultureInvariant);

    private static readonly Regex PendingPattern = new Regex(
        "\"file\"\\s*:\\s*\"([^\"]+)\"",
        RegexOptions.CultureInvariant);

    public sealed class Entry
    {
        public string FileName;
        public string Kind;
        public DateTime Time;
        public long Size;
        public string ApkVersion;
        public long Migration;
    }

    public sealed class Result
    {
        public bool Ok;
        public string Message;
        public Entry Entry;

        public static Result Fail(string message) => new Result { Ok = false, Message = message };
    }

    private readonly ISprkSqliteOps ops;
    private readonly Func<DateTime> now;
    private readonly Action<string, bool> log;

    public string DbPath { get; }
    public string BackupDir { get; }

    public SprkOfflineBackupStore(string dbPath, ISprkSqliteOps ops, Func<DateTime> now = null, Action<string, bool> log = null)
    {
        DbPath = dbPath;
        BackupDir = Path.Combine(Path.GetDirectoryName(dbPath) ?? ".", FolderName);
        this.ops = ops;
        this.now = now ?? (() => DateTime.Now);
        this.log = log ?? ((m, f) => { });
    }

    public string PendingPath => Path.Combine(BackupDir, PendingFileName);

    // ------------------------------------------------------------------
    // Danh sách / tên file
    // ------------------------------------------------------------------

    public static bool TryParse(string fileName, out Entry entry)
    {
        entry = null;
        if (string.IsNullOrEmpty(fileName))
        {
            return false;
        }
        Match m = NamePattern.Match(fileName);
        if (!m.Success)
        {
            return false;
        }
        if (!DateTime.TryParseExact(m.Groups[2].Value, "yyyyMMdd-HHmmss", CultureInfo.InvariantCulture, DateTimeStyles.None, out DateTime time))
        {
            return false;
        }
        entry = new Entry
        {
            FileName = fileName,
            Kind = m.Groups[1].Value,
            Time = time,
            ApkVersion = m.Groups[3].Value,
            Migration = long.Parse(m.Groups[4].Value, CultureInfo.InvariantCulture),
        };
        return true;
    }

    public static string SanitizeVersion(string version)
    {
        if (string.IsNullOrWhiteSpace(version))
        {
            return "0";
        }
        var sb = new StringBuilder(version.Length);
        foreach (char c in version.Trim())
        {
            sb.Append(char.IsLetterOrDigit(c) && c < 128 || c == '.' || c == '-' ? c : '_');
        }
        return sb.ToString();
    }

    public static string BuildName(string kind, DateTime time, string apkVersion, long migration)
    {
        return "kr-" + kind + "-" + time.ToString("yyyyMMdd-HHmmss", CultureInfo.InvariantCulture)
            + "-v" + SanitizeVersion(apkVersion) + "-m" + migration.ToString(CultureInfo.InvariantCulture) + ".db";
    }

    /// <summary>Các bản sao lưu hợp lệ, mới nhất trước.</summary>
    public List<Entry> List()
    {
        var result = new List<Entry>();
        if (!Directory.Exists(BackupDir))
        {
            return result;
        }
        foreach (string path in Directory.GetFiles(BackupDir, "kr-*.db"))
        {
            if (TryParse(Path.GetFileName(path), out Entry e))
            {
                e.Size = new FileInfo(path).Length;
                result.Add(e);
            }
        }
        return result.OrderByDescending(e => e.Time).ThenByDescending(e => e.FileName, StringComparer.Ordinal).ToList();
    }

    // ------------------------------------------------------------------
    // Dọn dẹp
    // ------------------------------------------------------------------

    /// <summary>Xóa `*.partial` (bản ghi dở) và file tạm khôi phục còn sót. Không đụng bản hợp lệ hay DB gốc.</summary>
    public void CleanupLeftovers()
    {
        try
        {
            if (Directory.Exists(BackupDir))
            {
                foreach (string path in Directory.GetFiles(BackupDir))
                {
                    string name = Path.GetFileName(path);
                    if (name.Contains(PartialSuffix))
                    {
                        TryDelete(path);
                        log("backup: removed leftover " + name, false);
                    }
                }
            }
            string restoreTmp = RestoreTmpPath;
            DeleteWithSidecars(restoreTmp);
        }
        catch (Exception e)
        {
            log("backup: cleanup leftovers failed: " + e.Message, true);
        }
    }

    public static bool IsAutomatic(string kind) => kind == KindAuto || kind == KindPreRestore;

    /// <summary>
    /// Xoay vòng: giữ <see cref="ManualKeep"/> bản tay và <see cref="AutoKeep"/> bản tự động mới nhất,
    /// xóa phần còn lại. Không bao giờ xóa bản đang hẹn khôi phục (`restore-pending.json`) hay
    /// <paramref name="keepFile"/>. Trả số file đã xóa.
    /// </summary>
    public int PruneAll(string keepFile = null)
    {
        int removed = 0;
        try
        {
            string pending = PendingRestoreFile();
            List<Entry> all = List();
            var doomed = all.Where(e => e.Kind == KindManual).Skip(ManualKeep)
                .Concat(all.Where(e => IsAutomatic(e.Kind)).Skip(AutoKeep))
                .Where(e => e.FileName != pending && e.FileName != keepFile)
                .ToList();
            foreach (Entry e in doomed)
            {
                string path = Path.Combine(BackupDir, e.FileName);
                DeleteWithSidecars(path);
                if (!File.Exists(path))
                {
                    removed++;
                    log("backup: rotated out " + e.FileName, false);
                }
            }
        }
        catch (Exception e)
        {
            log("backup: rotation failed (backups kept): " + e.Message, true);
        }
        return removed;
    }

    // ------------------------------------------------------------------
    // Tạo bản sao lưu
    // ------------------------------------------------------------------

    /// <summary>
    /// Sao lưu khi CHƯA có ai mở DB (lúc boot, trước `start_server`):
    /// checkpoint WAL → copy ra `*.partial` → `quick_check` → đổi tên chính thức.
    /// DB gốc chỉ bị checkpoint (không mất dữ liệu), không bao giờ bị ghi đè hay xóa.
    /// </summary>
    public Result BackupClosedDb(string kind, string apkVersion)
    {
        if (!File.Exists(DbPath))
        {
            return Result.Fail("Không có kingsraid.db để sao lưu");
        }
        if (!ops.Checkpoint(DbPath, out string cpErr))
        {
            return Result.Fail("Không checkpoint được WAL: " + cpErr);
        }
        return Produce(kind, apkVersion, partial =>
        {
            File.Copy(DbPath, partial, overwrite: false);
            FlushToDisk(partial);
            return null;
        });
    }

    /// <summary>
    /// Sao lưu khi server đang giữ DB: `writer(partialPath)` phải tạo bản nhất quán
    /// (FFI `backup_database` → `VACUUM INTO` trên pool ghi). Trả 0 khi thành công.
    /// </summary>
    public Result BackupWith(Func<string, int> writer, string kind, string apkVersion)
    {
        return Produce(kind, apkVersion, partial =>
        {
            int rc = writer(partial);
            return rc == 0 ? null : "backup_database trả mã " + rc;
        });
    }

    private Result Produce(string kind, string apkVersion, Func<string, string> write)
    {
        string partial = null;
        try
        {
            Directory.CreateDirectory(BackupDir);
            DateTime stamp = now();
            partial = Path.Combine(BackupDir, "kr-" + kind + "-" + stamp.ToString("yyyyMMdd-HHmmss", CultureInfo.InvariantCulture) + PartialSuffix);
            DeleteWithSidecars(partial);

            string writeErr = write(partial);
            if (writeErr != null)
            {
                DeleteWithSidecars(partial);
                return Result.Fail(writeErr);
            }
            if (!ops.QuickCheck(partial, out long migration, out string qcErr))
            {
                DeleteWithSidecars(partial);
                return Result.Fail("Bản sao lưu không qua quick_check: " + qcErr);
            }
            DeleteSidecars(partial);

            string finalName = BuildName(kind, stamp, apkVersion, migration);
            for (int i = 1; File.Exists(Path.Combine(BackupDir, finalName)) && i < 120; i++)
            {
                finalName = BuildName(kind, stamp.AddSeconds(i), apkVersion, migration);
            }
            string finalPath = Path.Combine(BackupDir, finalName);
            File.Move(partial, finalPath);
            partial = null;

            TryParse(finalName, out Entry entry);
            entry.Size = new FileInfo(finalPath).Length;
            log($"backup: wrote {finalName} ({entry.Size} bytes)", false);
            return new Result { Ok = true, Entry = entry, Message = finalName };
        }
        catch (Exception e)
        {
            if (partial != null)
            {
                DeleteWithSidecars(partial);
            }
            return Result.Fail(e.GetType().Name + ": " + e.Message);
        }
    }

    // ------------------------------------------------------------------
    // Sao lưu tự động lúc boot
    // ------------------------------------------------------------------

    /// <summary>
    /// Chạy ở boot trước `start_server`: sao lưu `auto` khi phiên bản APK khác lần trước hoặc chưa có bản `auto` nào.
    /// Máy mới vừa copy DB mẫu thì bỏ qua. Trả null nếu không cần sao lưu.
    /// </summary>
    public Result RunAutoIfNeeded(string apkVersion, bool freshTemplate)
    {
        if (freshTemplate)
        {
            log("backup: fresh template DB, auto backup skipped", false);
            return null;
        }
        string marker = Path.Combine(BackupDir, LastAutoFileName);
        string last = File.Exists(marker) ? File.ReadAllText(marker, Encoding.UTF8).Trim() : string.Empty;
        bool hasAuto = List().Any(e => e.Kind == KindAuto);
        if (hasAuto && string.Equals(last, apkVersion ?? string.Empty, StringComparison.Ordinal))
        {
            return null;
        }
        Result r = BackupClosedDb(KindAuto, apkVersion);
        if (r.Ok)
        {
            File.WriteAllText(marker, apkVersion ?? string.Empty, new UTF8Encoding(false));
            PruneAll();
            WriteEvent("Đã tự động sao lưu trước khi cập nhật: " + r.Entry.FileName);
        }
        else
        {
            log("backup: auto backup failed (game continues on the untouched DB): " + r.Message, true);
            WriteEvent("Sao lưu tự động thất bại: " + r.Message);
        }
        return r;
    }

    // ------------------------------------------------------------------
    // Khôi phục (đặt lịch → áp dụng ở boot sau)
    // ------------------------------------------------------------------

    /// <summary>Ghi `restore-pending.json`. Trả null khi thành công, ngược lại là thông báo lỗi.</summary>
    public string StageRestore(string fileName)
    {
        string name = Path.GetFileName(fileName ?? string.Empty);
        if (!TryParse(name, out _) || !File.Exists(Path.Combine(BackupDir, name)))
        {
            return "Không tìm thấy bản sao lưu " + name;
        }
        try
        {
            string json = "{\"file\":\"" + name + "\",\"staged_at\":\""
                + now().ToString("yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture) + "\"}";
            string tmp = PendingPath + ".tmp";
            File.WriteAllText(tmp, json, new UTF8Encoding(false));
            if (File.Exists(PendingPath))
            {
                File.Delete(PendingPath);
            }
            File.Move(tmp, PendingPath);
            log("backup: restore staged from " + name, false);
            return null;
        }
        catch (Exception e)
        {
            return e.Message;
        }
    }

    public string PendingRestoreFile()
    {
        try
        {
            if (!File.Exists(PendingPath))
            {
                return null;
            }
            Match m = PendingPattern.Match(File.ReadAllText(PendingPath, Encoding.UTF8));
            return m.Success ? Path.GetFileName(m.Groups[1].Value) : null;
        }
        catch
        {
            return null;
        }
    }

    public void CancelPendingRestore()
    {
        TryDelete(PendingPath);
    }

    private string RestoreTmpPath => DbPath + ".restore.tmp";

    /// <summary>
    /// Áp dụng `restore-pending.json` ở boot (server CHƯA mở DB). Trả null nếu không có lịch khôi phục.
    /// Thứ tự: xóa file pending (không lặp vô hạn) → sao lưu `prerestore` DB hiện tại → copy bản chọn ra
    /// `.restore.tmp` → `quick_check` → xóa `-wal`/`-shm` cũ → thay file DB bằng đổi tên nguyên tử.
    /// Lỗi ở bất kỳ bước nào trước khi đổi tên: DB hiện tại giữ nguyên.
    /// </summary>
    public Result ApplyPendingRestore(string apkVersion)
    {
        if (!File.Exists(PendingPath))
        {
            return null;
        }
        string name = PendingRestoreFile();
        TryDelete(PendingPath);
        Result result = ApplyRestore(name, apkVersion);
        WriteEvent(result.Ok
            ? "Đã khôi phục dữ liệu từ " + name + ". Bản trước khi khôi phục: " + result.Message
            : "Khôi phục thất bại, dữ liệu hiện tại giữ nguyên: " + result.Message);
        log("backup: restore " + (result.Ok ? "applied from " + name : "failed: " + result.Message), !result.Ok);
        return result;
    }

    private Result ApplyRestore(string name, string apkVersion)
    {
        if (name == null || !TryParse(name, out Entry target))
        {
            return Result.Fail("restore-pending.json không hợp lệ");
        }
        string source = Path.Combine(BackupDir, name);
        if (!File.Exists(source))
        {
            return Result.Fail("Không còn file " + name);
        }

        Result pre = BackupClosedDb(KindPreRestore, apkVersion);
        if (!pre.Ok)
        {
            return Result.Fail("không tạo được bản trước-khôi-phục (" + pre.Message + ")");
        }
        // Xoay vòng chỉ sau khi đã chép xong bản nguồn (không bao giờ xóa nguồn trước khi dùng).
        try
        {
            return CopyRestore(name, source, target, pre);
        }
        finally
        {
            PruneAll(keepFile: name);
        }
    }

    private Result CopyRestore(string name, string source, Entry target, Result pre)
    {
        string tmp = RestoreTmpPath;
        try
        {
            DeleteWithSidecars(tmp);
            File.Copy(source, tmp);
            FlushToDisk(tmp);
            if (!ops.QuickCheck(tmp, out _, out string qcErr))
            {
                DeleteWithSidecars(tmp);
                return Result.Fail("bản sao lưu " + name + " hỏng (" + qcErr + ")");
            }
            DeleteSidecars(tmp);
            // WAL cũ không được áp lên DB mới.
            DeleteSidecars(DbPath);
            File.Replace(tmp, DbPath, null);
            return new Result { Ok = true, Entry = target, Message = pre.Entry.FileName };
        }
        catch (Exception e)
        {
            DeleteWithSidecars(tmp);
            return Result.Fail(e.GetType().Name + ": " + e.Message);
        }
    }

    // ------------------------------------------------------------------
    // Sự kiện gần nhất (hiện trong cửa sổ Sao lưu)
    // ------------------------------------------------------------------

    public void WriteEvent(string text)
    {
        try
        {
            Directory.CreateDirectory(BackupDir);
            File.WriteAllText(Path.Combine(BackupDir, LastEventFileName),
                now().ToString("dd/MM/yyyy HH:mm:ss", CultureInfo.InvariantCulture) + " — " + text, new UTF8Encoding(false));
        }
        catch
        {
        }
    }

    public string ReadEvent()
    {
        try
        {
            string path = Path.Combine(BackupDir, LastEventFileName);
            return File.Exists(path) ? File.ReadAllText(path, Encoding.UTF8) : string.Empty;
        }
        catch
        {
            return string.Empty;
        }
    }

    // ------------------------------------------------------------------
    // Tiện ích file
    // ------------------------------------------------------------------

    private static void FlushToDisk(string path)
    {
        using (var fs = new FileStream(path, FileMode.Open, FileAccess.ReadWrite, FileShare.Read))
        {
            fs.Flush(true);
        }
    }

    private static void DeleteSidecars(string path)
    {
        TryDelete(path + "-wal");
        TryDelete(path + "-shm");
        TryDelete(path + "-journal");
    }

    private static void DeleteWithSidecars(string path)
    {
        TryDelete(path);
        DeleteSidecars(path);
    }

    private static void TryDelete(string path)
    {
        try
        {
            if (File.Exists(path))
            {
                File.Delete(path);
            }
        }
        catch
        {
        }
    }
}
