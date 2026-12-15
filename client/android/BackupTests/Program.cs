using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

// Offline backup rotation (SprkOfflineBackupStore.cs): 1 manual + 2 automatic backups,
// old ones removed only after the new one is written, pending restores never removed,
// restores still work from every kept backup. SQLite is faked: a "database" is a text file
// that passes quick_check while it starts with "DB:".
int passed = 0;
void Check(bool ok, string what)
{
    if (!ok) throw new Exception("FAIL " + what);
    passed++;
    Console.WriteLine("PASS " + what);
}

string root = Path.Combine(Path.GetTempPath(), "sprk-backup-tests-" + Guid.NewGuid().ToString("N"));
Directory.CreateDirectory(root);
try
{
    DateTime clock = new DateTime(2026, 12, 15, 7, 0, 0);
    DateTime Now() => clock = clock.AddSeconds(1);
    string db = Path.Combine(root, "kingsraid.db");
    var log = new List<string>();
    SprkOfflineBackupStore Store() => new SprkOfflineBackupStore(db, new FakeOps(), Now, (m, f) => log.Add(m));
    int Manual(SprkOfflineBackupStore s) => s.List().Count(e => e.Kind == "manual");
    int Auto(SprkOfflineBackupStore s) => s.List().Count(e => SprkOfflineBackupStore.IsAutomatic(e.Kind));
    // Manual backups go through the server's VACUUM INTO; here: copy the DB.
    int Vacuum(string dest) { File.Copy(db, dest); return 0; }
    SprkOfflineBackupStore.Result ManualBackup(SprkOfflineBackupStore s)
    {
        var r = s.BackupWith(Vacuum, "manual", "2026.12.15.1");
        if (r.Ok) s.PruneAll();
        return r;
    }

    // --- manual: one copy, replaced only by a good new one -------------------------------
    File.WriteAllText(db, "DB:v1");
    var store = Store();
    var m1 = ManualBackup(store);
    Check(m1.Ok && Manual(store) == 1, "first manual backup kept");
    File.WriteAllText(db, "DB:v2");
    var m2 = ManualBackup(store);
    Check(m2.Ok && Manual(store) == 1 && store.List()[0].FileName == m2.Entry.FileName, "second manual backup replaces the first");
    Check(File.ReadAllText(Path.Combine(store.BackupDir, m2.Entry.FileName)) == "DB:v2", "the kept manual backup holds the new data");
    Check(!File.Exists(Path.Combine(store.BackupDir, m1.Entry.FileName)), "the old manual file is deleted");

    var failed = store.BackupWith(dest => { File.WriteAllText(dest, "DB:half"); return 7; }, "manual", "2026.12.15.1");
    Check(!failed.Ok && Manual(store) == 1 && store.List()[0].FileName == m2.Entry.FileName, "failed manual backup keeps the old manual");
    var corrupt = store.BackupWith(dest => { File.WriteAllText(dest, "broken"); return 0; }, "manual", "2026.12.15.1");
    Check(!corrupt.Ok && Manual(store) == 1 && store.List()[0].FileName == m2.Entry.FileName, "manual backup failing quick_check keeps the old manual");
    Check(!Directory.GetFiles(store.BackupDir).Any(f => f.Contains(".partial")), "no partial files left");

    // --- automatic: two newest, rotated on the third -----------------------------------------
    var autos = new List<string>();
    for (int i = 1; i <= 3; i++)
    {
        File.WriteAllText(db, "DB:apk" + i);
        var r = Store().RunAutoIfNeeded("2026.12.15." + (10 + i), freshTemplate: false);
        Check(r != null && r.Ok, "auto backup for APK " + i);
        autos.Add(r.Entry.FileName);
    }
    store = Store();
    Check(Auto(store) == 2 && Manual(store) == 1, "three autos leave the two newest (+1 manual)");
    Check(!File.Exists(Path.Combine(store.BackupDir, autos[0])), "the oldest auto file is deleted");
    Check(store.List().Where(e => e.Kind == "auto").Select(e => e.FileName).OrderBy(x => x).SequenceEqual(autos.Skip(1).OrderBy(x => x)), "the two newest autos are the ones kept");
    Check(Store().RunAutoIfNeeded("2026.12.15.13", false) == null, "same APK version: no new auto");
    Check(File.ReadAllText(db) == "DB:apk3", "live DB untouched by rotation");

    // --- cleanup of an old folder (the 9 backups on the phone) ------------------------------
    string dir = store.BackupDir;
    foreach (string f in Directory.GetFiles(dir, "kr-*.db")) File.Delete(f);
    var seeded = new List<(string kind, DateTime t)>
    {
        ("manual", new DateTime(2026, 12, 15, 7, 29, 46)), ("auto", new DateTime(2026, 12, 15, 7, 28, 25)),
        ("auto", new DateTime(2026, 12, 15, 5, 33, 3)), ("manual", new DateTime(2026, 12, 15, 5, 29, 24)),
        ("auto", new DateTime(2026, 12, 14, 23, 25, 48)), ("auto", new DateTime(2026, 12, 14, 22, 18, 9)),
        ("prerestore", new DateTime(2026, 12, 14, 20, 0, 0)), ("auto", new DateTime(2026, 12, 13, 16, 0, 0)),
        ("manual", new DateTime(2026, 12, 13, 9, 0, 0)),
    };
    foreach (var (kind, t) in seeded)
    {
        File.WriteAllText(Path.Combine(dir, SprkOfflineBackupStore.BuildName(kind, t, "old", 5)), "DB:" + kind + t.Ticks);
    }
    store = Store();
    Check(store.List().Count == 9, "nine old backups seeded");
    int removed = store.PruneAll();
    var left = store.List();
    Check(removed == 6 && left.Count == 3, "cleanup leaves 3 of 9 backups (removed " + removed + ")");
    Check(left.Count(e => e.Kind == "manual") == 1 && left.First(e => e.Kind == "manual").Time == new DateTime(2026, 12, 15, 7, 29, 46), "cleanup keeps the newest manual");
    Check(left.Where(e => e.Kind != "manual").Select(e => e.Time).SequenceEqual(new[] { new DateTime(2026, 12, 15, 7, 28, 25), new DateTime(2026, 12, 15, 5, 33, 3) }), "cleanup keeps the two newest automatic");
    Check(Directory.GetFiles(dir, "kr-*.db").Length == 3, "cleanup deletes the files on disk");

    // --- pending restore is never rotated out ---------------------------------------------
    string oldAuto = left.Last().FileName;
    Check(store.StageRestore(oldAuto) == null, "restore of the older auto staged");
    File.WriteAllText(db, "DB:apk4");
    var r4 = Store().RunAutoIfNeeded("2026.12.15.14", false);
    Check(r4.Ok && File.Exists(Path.Combine(dir, oldAuto)), "pending restore file survives the next auto backup");

    // --- restore still works and rotation follows ------------------------------------------
    File.WriteAllText(db, "DB:current");
    var applied = Store().ApplyPendingRestore("2026.12.15.14");
    Check(applied != null && applied.Ok, "staged restore applied: " + applied?.Message);
    Check(File.ReadAllText(db) == File.ReadAllText(Path.Combine(dir, oldAuto)) || !File.Exists(Path.Combine(dir, oldAuto)), "DB holds the restored backup");
    store = Store();
    var pre = store.List().First(e => e.Kind == "prerestore");
    Check(File.ReadAllText(Path.Combine(dir, pre.FileName)) == "DB:current", "data before the restore kept as an automatic backup");
    store.PruneAll();
    Check(Manual(store) == 1 && Auto(store) == 2 && store.List().Count == 3, "after the next boot rotation: 1 manual + 2 automatic");

    string manualFile = store.List().First(e => e.Kind == "manual").FileName;
    string manualData = File.ReadAllText(Path.Combine(dir, manualFile));
    Check(store.StageRestore(manualFile) == null, "restore of the manual backup staged");
    var appliedManual = Store().ApplyPendingRestore("2026.12.15.14");
    Check(appliedManual.Ok && File.ReadAllText(db) == manualData, "manual backup restored");
    store = Store();
    store.PruneAll();
    Check(Manual(store) == 1 && Auto(store) == 2, "rotation after restoring the manual backup");
    Check(File.Exists(db), "live DB never deleted");

    // A failing restore keeps the current DB.
    string goodAuto = store.List().First(e => e.Kind != "manual").FileName;
    File.WriteAllText(Path.Combine(dir, goodAuto), "broken");
    File.WriteAllText(db, "DB:keep");
    store.StageRestore(goodAuto);
    var bad = Store().ApplyPendingRestore("2026.12.15.14");
    Check(!bad.Ok && File.ReadAllText(db) == "DB:keep", "corrupt backup: restore refused, DB kept");
    Check(Store().List().Count <= 3 + 1, "rotation after a failed restore keeps at most one extra (the refused source)");
}
finally
{
    Directory.Delete(root, recursive: true);
}
Console.WriteLine($"{passed} backup rotation checks passed.");

sealed class FakeOps : ISprkSqliteOps
{
    public bool Checkpoint(string dbPath, out string error)
    {
        error = null;
        return true;
    }

    public bool QuickCheck(string dbPath, out long migration, out string error)
    {
        migration = 5;
        bool ok = File.ReadAllText(dbPath).StartsWith("DB:");
        error = ok ? null : "malformed";
        return ok;
    }
}
