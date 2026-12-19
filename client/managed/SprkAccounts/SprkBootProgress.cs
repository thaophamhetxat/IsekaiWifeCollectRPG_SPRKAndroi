using System;
using System.Collections;
using NGame2.NUI;
using NGame2.NUI.NManager;
using NGame2.NUI.NWindow;
using NVespa;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// Prompt Landing Loading: landing hiện ngay khi scene Login tải xong, trong lúc bootstrap Android vẫn
/// khởi động DB và server nội bộ ở nền (`SprkOfflineBoot.ServerCoroutine`). Lớp này chỉ ĐỌC trạng thái
/// đó (một nguồn sự thật: `AppDomain` "SPRK_BOOT_PHASE" = db → server → ready | failed) và vẽ nó bằng UI
/// sẵn có của game: dòng chữ `LoginBackground.Label_Message` và thanh tím sát đáy
/// `LoginPatchDownloader.ProgressRoot` (không hộp mới, không phần trăm giả: mỗi giai đoạn chỉ nhích
/// trong đoạn của nó, thanh chỉ đầy khi tới `StateBase_WaitTouch`).
///
/// - `StateBase_QueryHost` (state đầu tiên gọi server) chờ ở <see cref="WaitForServer"/>.
/// - Lỗi: dòng chữ "Khởi động thất bại. Chạm để thử lại."; chạm gọi "SPRK_BOOT_RETRY" của bootstrap,
///   bootstrap chỉ chạy lại khi lần trước đã dừng hẳn (không tạo server/DB trùng).
/// - Chỉ chạy một lần mỗi tiến trình; PC (không có giai đoạn) giữ nguyên hành vi cũ. Biến môi trường
///   `SPRK_BOOT_SIMULATE=dbGiây,serverGiây[,fail]` mô phỏng các giai đoạn để thử trên PC.
/// - Mốc thời gian ghi vào `sprk-probe.txt` qua "SPRK_BOOT_MARK".
/// </summary>
public static class SprkBootProgress
{
	public const string PhaseDomainKey = "SPRK_BOOT_PHASE";

	public const string RetryDomainKey = "SPRK_BOOT_RETRY";

	public const string MarkDomainKey = "SPRK_BOOT_MARK";

	public const string PhaseDb = "db";

	public const string PhaseServer = "server";

	public const string PhaseReady = "ready";

	public const string PhaseFailed = "failed";

	// Đoạn thanh của từng giai đoạn: DB, máy chủ nội bộ, chuẩn bị đăng nhập.
	private static readonly float[] StageStart = { 0f, 0.3f, 0.6f };

	private static readonly float[] StageEnd = { 0.3f, 0.6f, 1f };

	private static bool used;

	private static Driver driver;

	private static Simulation simulation;

	private static bool simulationChecked;

	// Luồng đăng nhập đã tới TAP TO PLAY: landing mở muộn hơn thì không bật thanh nữa.
	private static bool reachedTouch;

	/// <summary>Đang hiển thị tiến trình khởi động trên landing (chặn chữ trạng thái gốc của game).</summary>
	public static bool Active { get; private set; }

	/// <summary>`true` khi cửa sổ thanh tải đang do lớp này điều khiển (patch downloader không tự cập nhật).</summary>
	public static bool OwnsBar { get; private set; }

	public static string Phase
	{
		get
		{
			if (!simulationChecked)
			{
				simulationChecked = true;
				simulation = Simulation.FromEnvironment();
			}
			if (simulation != null)
			{
				return simulation.Phase;
			}
			return AppDomain.CurrentDomain.GetData(PhaseDomainKey) as string;
		}
	}

	/// <summary>Server sẵn sàng (PC không có giai đoạn nên luôn sẵn sàng).</summary>
	public static bool ServerReady
	{
		get
		{
			string phase = Phase;
			return phase == null || phase == PhaseReady;
		}
	}

	/// <summary>DB đã qua bước sao lưu/khôi phục, API sao lưu của Cài đặt đã đăng ký.</summary>
	public static bool DatabaseReady
	{
		get
		{
			string phase = Phase;
			if (phase == null || phase == PhaseServer || phase == PhaseReady)
			{
				return true;
			}
			return phase == PhaseFailed && AppDomain.CurrentDomain.GetData("SPRK_OFFLINE_BACKUP_API") != null;
		}
	}

	public static void Mark(string message)
	{
		if (AppDomain.CurrentDomain.GetData(MarkDomainKey) is Action<string> mark)
		{
			mark(message);
		}
		else if (simulation != null)
		{
			Debug.LogWarning("[SPRK-BOOT] mark: " + message);
		}
	}

	/// <summary>Gọi khi landing (`LoginBackground`) mở: bắt đầu hiển thị nếu khởi động nền chưa xong.</summary>
	public static void Begin(LoginBackground view)
	{
		if (used || view == null)
		{
			return;
		}
		used = true;
		if (reachedTouch || Phase == null)
		{
			return;
		}
		Mark("landing shown, phase " + Phase);
		Active = true;
		driver = view.gameObject.AddComponent<Driver>();
		driver.background = view;
	}

	/// <summary>Cổng chờ trước state đăng nhập đầu tiên gọi server.</summary>
	public static IEnumerator WaitForServer()
	{
		if (!ServerReady)
		{
			Mark("login flow waiting for server, phase " + Phase);
			while (!ServerReady)
			{
				yield return null;
			}
			Mark("server ready seen by login flow");
		}
	}

	/// <summary>Tới `StateBase_WaitTouch` (hoặc chọn cách đăng nhập): thanh đầy, ẩn, TAP TO PLAY hiện.</summary>
	public static void Complete()
	{
		reachedTouch = true;
		if (!Active)
		{
			return;
		}
		Active = false;
		Mark("tap ready");
		if (driver != null)
		{
			driver.Finish();
		}
	}

	/// <summary>Cửa sổ tải thật (`StateBase_PatchDownload`) sắp dùng thanh: trả lại ngay.</summary>
	public static void ReleaseBar()
	{
		if (driver != null)
		{
			driver.CloseBar();
		}
		Active = false;
	}

	private static void Retry()
	{
		Mark("retry tapped");
		if (simulation != null)
		{
			simulation.Retry();
		}
		else if (AppDomain.CurrentDomain.GetData(RetryDomainKey) is Action retry)
		{
			retry();
		}
	}

	private sealed class Simulation
	{
		private readonly float db;

		private readonly float server;

		private bool fail;

		private float start;

		public string Phase
		{
			get
			{
				float t = Time.realtimeSinceStartup - start;
				if (t < db)
				{
					return PhaseDb;
				}
				if (t < db + server)
				{
					return PhaseServer;
				}
				return fail ? PhaseFailed : PhaseReady;
			}
		}

		private Simulation(float db, float server, bool fail)
		{
			this.db = db;
			this.server = server;
			this.fail = fail;
			start = Time.realtimeSinceStartup;
		}

		public static Simulation FromEnvironment()
		{
			string raw = Environment.GetEnvironmentVariable("SPRK_BOOT_SIMULATE");
			if (string.IsNullOrEmpty(raw) || AppDomain.CurrentDomain.GetData(PhaseDomainKey) != null)
			{
				return null;
			}
			string[] parts = raw.Split(',');
			float.TryParse(parts[0], System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out float db);
			float server = 0f;
			if (parts.Length > 1)
			{
				float.TryParse(parts[1], System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out server);
			}
			bool fail = parts.Length > 2 && parts[2].Trim() == "fail";
			return new Simulation(Mathf.Max(0f, db), Mathf.Max(0f, server), fail);
		}

		public void Retry()
		{
			if (Phase == PhaseFailed)
			{
				fail = false;
				start = Time.realtimeSinceStartup;
			}
		}
	}

	private sealed class Driver : MonoBehaviour
	{
		public LoginBackground background;

		private LoginPatchDownloader bar;

		private float fill;

		private int stage = -1;

		private float stageTime;

		private string shownText;

		private float nextRetry;

		private bool finishing;

		private void Update()
		{
			if (finishing)
			{
				return;
			}
			if (!Active)
			{
				CloseBar();
				Destroy(this);
				return;
			}
			if (background == null || !background.IsFadeInComplete())
			{
				return;
			}
			EnsureBar();
			string phase = Phase;
			if (phase == PhaseFailed)
			{
				ShowText(SprkText.Get("Startup failed. Tap to try again."), animate: false);
				if (Time.realtimeSinceStartup >= nextRetry && (Input.GetMouseButtonDown(0) || (Input.touchCount > 0 && Input.GetTouch(0).phase == TouchPhase.Began)))
				{
					nextRetry = Time.realtimeSinceStartup + 1f;
					// Chữ theo lại giai đoạn thật từ đầu; thanh giữ nguyên chỗ cũ (chỉ tiến, không lùi).
					stage = -1;
					Retry();
				}
				SetFill(fill);
				return;
			}
			int current = phase == PhaseDb ? 0 : (phase == PhaseServer ? 1 : 2);
			if (current > stage)
			{
				stage = current;
				stageTime = Time.realtimeSinceStartup;
				fill = Mathf.Max(fill, StageStart[stage]);
			}
			// Chuyển động chờ trong giới hạn đoạn: tiến dần tới 90% đoạn, không bao giờ vượt sang đoạn sau.
			float t = Time.realtimeSinceStartup - stageTime;
			float target = StageStart[stage] + (StageEnd[stage] - StageStart[stage]) * 0.9f * (1f - Mathf.Exp(-t / 2.5f));
			fill = Mathf.Max(fill, target);
			SetFill(fill);
			string text = stage == 0 ? "Starting database." : (stage == 1 ? "Starting local server." : "Preparing to log in.");
			ShowText(SprkText.Get(text), animate: true);
		}

		private void EnsureBar()
		{
			if (bar != null)
			{
				return;
			}
			if (!SceneAutoBehaviour<LoginManagement>.isValidInstance)
			{
				return;
			}
			bar = SceneAutoBehaviour<LoginManagement>.instance.GetInstance<LoginPatchDownloader>();
			if (bar == null)
			{
				return;
			}
			OwnsBar = true;
			ShowProgressOnly();
			bar.Open();
			ShowProgressOnly();
		}

		private void ShowProgressOnly()
		{
			UIHelper.EnableGameObject(bar.SelectSpecRoot, enable: false);
			UIHelper.EnableGameObject(bar.SelectDownloadTypeRoot, enable: false);
			UIHelper.EnableGameObject(bar.FirstDownloadRoot, enable: false);
			UIHelper.EnableGameObject(bar.SelctDownloadRoot, enable: false);
			UIHelper.EnableGameObject(bar.ProgressRoot, enable: true);
			UIHelper.SetLabelText(bar.ProgressLabel, string.Empty);
		}

		private void SetFill(float value)
		{
			if (bar != null && bar.Sprite_LoadingBar != null)
			{
				if (!bar.ProgressRoot.gameObject.activeSelf)
				{
					ShowProgressOnly();
				}
				UIHelper.SetSpriteFillAmount(bar.Sprite_LoadingBar, value);
			}
		}

		private void ShowText(string text, bool animate)
		{
			if (text == shownText)
			{
				return;
			}
			shownText = text;
			background.SetMessage(text, animate);
		}

		public void Finish()
		{
			if (finishing)
			{
				return;
			}
			finishing = true;
			fill = 1f;
			SetFill(1f);
			StartCoroutine(HideAfterFull());
		}

		private IEnumerator HideAfterFull()
		{
			// Giữ thanh đầy một nhịp ngắn cho mắt thấy, rồi ẩn; TAP TO PLAY đã mở cùng lúc ở WaitTouch.
			float until = Time.realtimeSinceStartup + 0.3f;
			while (Time.realtimeSinceStartup < until && OwnsBar)
			{
				yield return null;
			}
			CloseBar();
			Destroy(this);
		}

		public void CloseBar()
		{
			if (!OwnsBar)
			{
				return;
			}
			OwnsBar = false;
			if (bar != null)
			{
				bar.Close2(immediately: true);
			}
		}

		private void OnDestroy()
		{
			if (driver == this)
			{
				driver = null;
			}
			CloseBar();
		}
	}
}
