using System;
using System.Globalization;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using UnityEngine;

/// <summary>
/// Sao lưu / khôi phục `kingsraid.db` cho APK Offline (Prompt Hero Info 2).
///
/// - Boot (`RunBootMaintenance`, gọi sau Bước 1A và TRƯỚC Bước 3 của `SprkOfflineBoot`): lúc này chưa ai
///   mở DB, nên được phép dùng SQLite Android để checkpoint/kiểm tra. Áp dụng lịch khôi phục nếu có,
///   nếu không thì sao lưu `auto` khi đổi phiên bản APK (bản đầu tiên = bản nền).
/// - Khi đang chơi: KHÔNG mở DB bằng SQLite Android (hai thư viện SQLite trong một tiến trình có thể làm
///   hỏng DB); bản sao tay đi qua FFI `backup_database` → `VACUUM INTO` trên pool ghi của server Rust.
/// - Code hot-update (`SprkAccounts`) gọi qua `AppDomain` key <see cref="ApiDomainKey"/>, kiểu
///   `Func&lt;string, string, string&gt;(command, arg)`, không `DllImport` trực tiếp.
/// </summary>
public static class SprkOfflineBackup
{
    public const string ApiDomainKey = "SPRK_OFFLINE_BACKUP_API";

    [DllImport("kr_server", CallingConvention = CallingConvention.Cdecl)]
    private static extern int backup_database(byte[] dest_path);

    private static SprkOfflineBackupStore store;
    private static Action<string, bool> logSink;

    /// <summary>Gọi ở boot, sau khi đã có `kingsraid.db` và trước khi bất kỳ ai mở DB.</summary>
    public static void RunBootMaintenance(string dbPath, bool freshTemplate, Action<string> setStatus, Action<string, bool> log)
    {
        logSink = log;
        try
        {
            store = new SprkOfflineBackupStore(dbPath, new AndroidSqliteOps(), null, log);
            store.CleanupLeftovers();

            if (store.PendingRestoreFile() != null || System.IO.File.Exists(store.PendingPath))
            {
                setStatus?.Invoke("Đang khôi phục dữ liệu từ bản sao lưu…");
                store.ApplyPendingRestore(Application.version);
            }
            else
            {
                setStatus?.Invoke("Đang kiểm tra sao lưu dữ liệu…");
                store.RunAutoIfNeeded(Application.version, freshTemplate);
            }
            // Xoay vòng 1 tay + 2 tự động, kể cả các bản thừa từ phiên bản trước.
            store.PruneAll();
        }
        catch (Exception e)
        {
            // Sao lưu không bao giờ chặn vào game: DB gốc vẫn nguyên.
            log?.Invoke("backup: boot maintenance failed: " + e.Message, true);
        }
        AppDomain.CurrentDomain.SetData(ApiDomainKey, new Func<string, string, string>(Dispatch));
    }

    /// <summary>
    /// Lệnh cho UI hot-update:
    /// - `list` → mỗi dòng `file|kind|yyyyMMddHHmmss|size|apk|migration`.
    /// - `backup` → `OK|file|size|yyyyMMddHHmmss` hoặc `ERR|lý do` (bản sao tay qua `VACUUM INTO`).
    /// - `restore` (arg = file) → `OK` hoặc `ERR|lý do` (chỉ đặt lịch, áp dụng ở lần mở game sau).
    /// - `pending` → tên file đang chờ khôi phục hoặc rỗng; `cancel` → hủy lịch khôi phục.
    /// - `event` → sự kiện sao lưu/khôi phục gần nhất; `dir` → thư mục sao lưu.
    /// </summary>
    private static string Dispatch(string command, string arg)
    {
        try
        {
            if (store == null)
            {
                return "ERR|Chưa khởi tạo kho sao lưu";
            }
            switch (command)
            {
                case "list":
                    return string.Join("\n", store.List().Select(e => string.Join("|",
                        e.FileName,
                        e.Kind,
                        e.Time.ToString("yyyyMMddHHmmss", CultureInfo.InvariantCulture),
                        e.Size.ToString(CultureInfo.InvariantCulture),
                        e.ApkVersion,
                        e.Migration.ToString(CultureInfo.InvariantCulture))));
                case "backup":
                {
                    if (!SprkOfflineBoot.ServerRunning)
                    {
                        return "ERR|Server nội bộ chưa chạy";
                    }
                    SprkOfflineBackupStore.Result r = store.BackupWith(
                        partial => backup_database(Utf8Z(partial)),
                        SprkOfflineBackupStore.KindManual,
                        Application.version);
                    if (!r.Ok)
                    {
                        logSink?.Invoke("backup: manual backup failed: " + r.Message, true);
                        return "ERR|" + r.Message;
                    }
                    // Bản tay mới đã ghi xong và qua quick_check: giờ mới thay bản tay cũ.
                    store.PruneAll();
                    store.WriteEvent("Đã sao lưu tay: " + r.Entry.FileName);
                    return "OK|" + r.Entry.FileName + "|" + r.Entry.Size.ToString(CultureInfo.InvariantCulture)
                        + "|" + r.Entry.Time.ToString("yyyyMMddHHmmss", CultureInfo.InvariantCulture);
                }
                case "restore":
                {
                    string err = store.StageRestore(arg);
                    return err == null ? "OK" : "ERR|" + err;
                }
                case "pending":
                    return store.PendingRestoreFile() ?? string.Empty;
                case "cancel":
                    store.CancelPendingRestore();
                    return "OK";
                case "event":
                    return store.ReadEvent();
                case "dir":
                    return store.BackupDir;
                default:
                    return "ERR|Lệnh không hỗ trợ: " + command;
            }
        }
        catch (Exception e)
        {
            return "ERR|" + e.GetType().Name + ": " + e.Message;
        }
    }

    private static byte[] Utf8Z(string text)
    {
        int len = Encoding.UTF8.GetByteCount(text);
        byte[] buf = new byte[len + 1];
        Encoding.UTF8.GetBytes(text, 0, text.Length, buf, 0);
        buf[len] = 0;
        return buf;
    }

    /// <summary>SQLite của Android — chỉ dùng khi server Rust chưa mở file đó.</summary>
    private sealed class AndroidSqliteOps : ISprkSqliteOps
    {
        // OPEN_READWRITE (0) | NO_LOCALIZED_COLLATORS (0x10): không tạo bảng `android_metadata`.
        private const int OpenFlags = 0x00000010;

        private static AndroidJavaObject Open(AndroidJavaClass sqliteClass, string path)
        {
            return sqliteClass.CallStatic<AndroidJavaObject>("openDatabase", path, null, OpenFlags);
        }

        public bool Checkpoint(string dbPath, out string error)
        {
            error = null;
            try
            {
                using var sqliteClass = new AndroidJavaClass("android.database.sqlite.SQLiteDatabase");
                using var db = Open(sqliteClass, dbPath);
                if (db == null)
                {
                    error = "openDatabase null";
                    return false;
                }
                try
                {
                    using var cursor = db.Call<AndroidJavaObject>("rawQuery", "PRAGMA wal_checkpoint(TRUNCATE)", null);
                    int busy = 0;
                    if (cursor != null)
                    {
                        if (cursor.Call<bool>("moveToFirst"))
                        {
                            busy = cursor.Call<int>("getInt", 0);
                        }
                        cursor.Call("close");
                    }
                    if (busy != 0)
                    {
                        error = "checkpoint busy";
                        return false;
                    }
                    return true;
                }
                finally
                {
                    db.Call("close");
                }
            }
            catch (Exception e)
            {
                error = e.Message;
                return false;
            }
        }

        public bool QuickCheck(string dbPath, out long migration, out string error)
        {
            migration = 0;
            error = null;
            try
            {
                using var sqliteClass = new AndroidJavaClass("android.database.sqlite.SQLiteDatabase");
                using var db = Open(sqliteClass, dbPath);
                if (db == null)
                {
                    error = "openDatabase null";
                    return false;
                }
                try
                {
                    string check = null;
                    using (var cursor = db.Call<AndroidJavaObject>("rawQuery", "PRAGMA quick_check", null))
                    {
                        if (cursor != null)
                        {
                            if (cursor.Call<bool>("moveToFirst"))
                            {
                                check = cursor.Call<string>("getString", 0);
                            }
                            cursor.Call("close");
                        }
                    }
                    if (!string.Equals(check, "ok", StringComparison.Ordinal))
                    {
                        error = check ?? "quick_check không trả kết quả";
                        return false;
                    }
                    try
                    {
                        using var cursor = db.Call<AndroidJavaObject>("rawQuery", "SELECT IFNULL(MAX(version), 0) FROM _sqlx_migrations", null);
                        if (cursor != null)
                        {
                            if (cursor.Call<bool>("moveToFirst"))
                            {
                                migration = cursor.Call<long>("getLong", 0);
                            }
                            cursor.Call("close");
                        }
                    }
                    catch (Exception)
                    {
                        migration = 0;
                    }
                    return true;
                }
                finally
                {
                    db.Call("close");
                }
            }
            catch (Exception e)
            {
                error = e.Message;
                return false;
            }
        }
    }
}
