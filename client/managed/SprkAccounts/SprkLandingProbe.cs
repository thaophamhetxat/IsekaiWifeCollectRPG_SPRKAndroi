using System.Text;
using NGame2.NUI;
using NGame2.NUI.NManager;
using NGame2.NUI.NWindow;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// Login-screen fixture for Prompt Landing Loading (client automation "landing-probe", profile
/// "landing-*"), run at TAP TO PLAY. A PC test account is not logged in there, so the probe puts the
/// landing into the logged-in layout the phone shows (Nickname, Log Out, "Social Login — Guest", the
/// guest notice above TAP TO PLAY):
/// - "raw": that layout as the game's `LoginAccountInfo.Refresh` and the old guest notice built it.
/// - "clean": the same, then the real calls the game makes (`LoginBackground.ShowMessage` with the guest
///   notice requested, `SprkAccounts.CleanLoginInfo`); checks Log Out, Social Login and the notice are
///   inactive (no hidden click area), Nickname, Introduction and Settings stay.
/// </summary>
public static class SprkLandingProbe
{
	public static string Run(string mode)
	{
		LoginManagement manager = SceneAutoBehaviour<LoginManagement>.instance;
		LoginAccountInfo info = manager.GetInstance<LoginAccountInfo>();
		LoginBackground background = manager.GetInstance<LoginBackground>();
		Check(info != null && info.gameObject.activeInHierarchy, "LoginAccountInfo is not open (wait for TAP TO PLAY)");
		Check(background != null, "LoginBackground missing");
		UIHelper.EnableGameObject(info.NickNameRoot, enable: true);
		UIHelper.EnableGameObject(info.LogoutButtonRoot, enable: true);
		UIHelper.EnableGameObject(info.LoginTypeRoot, enable: true);
		UIHelper.SetLabelText(info.Label_TeamName, "ThaoPT");
		UIHelper.SetLabelText(info.Label_LoginType, "Guest");
		UIHelper.EnableGameObject(background.GuestLoginMessageRoot, enable: true);
		info.AccountInfoGrid.Reposition();
		info.ButtonGrid.Reposition();
		if (mode == "raw")
		{
			return Describe(info, background, "raw");
		}
		background.ShowMessage(showUnsuitableMsg: false, showGuestLoginMsg: true);
		SprkAccounts.CleanLoginInfo(info);
		Check(!info.LogoutButtonRoot.activeInHierarchy, "Log Out still visible");
		Check(!info.LoginTypeRoot.activeInHierarchy, "Social Login still visible");
		Check(!background.GuestLoginMessageRoot.gameObject.activeInHierarchy, "guest notice still visible");
		Check(info.NickNameRoot.activeInHierarchy, "Nickname hidden");
		Check(info.LanguageButtonRoot.activeInHierarchy, "Settings hidden");
		Check(info.GameIntroduceButtonRoot.activeInHierarchy, "Introduction hidden");
		return Describe(info, background, "PASS clean");
	}

	private static string Describe(LoginAccountInfo info, LoginBackground background, string head)
	{
		StringBuilder sb = new StringBuilder(head);
		Add(sb, "nickname", info.NickNameRoot);
		Add(sb, "logout", info.LogoutButtonRoot);
		Add(sb, "loginType", info.LoginTypeRoot);
		Add(sb, "guestNotice", background.GuestLoginMessageRoot.gameObject);
		Add(sb, "settings", info.LanguageButtonRoot);
		Add(sb, "introduction", info.GameIntroduceButtonRoot);
		int colliders = 0;
		foreach (Collider c in info.GetComponentsInChildren<Collider>(includeInactive: false))
		{
			if (c.enabled)
			{
				colliders++;
				sb.Append(" click=").Append(c.name);
			}
		}
		sb.Append(" activeClickAreas=").Append(colliders);
		return sb.ToString();
	}

	private static void Add(StringBuilder sb, string name, GameObject go)
	{
		sb.Append(' ').Append(name).Append('=');
		if (go == null)
		{
			sb.Append("missing");
			return;
		}
		sb.Append(go.activeInHierarchy ? "shown" : "hidden");
		foreach (UILabel label in go.GetComponentsInChildren<UILabel>(includeInactive: true))
		{
			if (!string.IsNullOrEmpty(label.text))
			{
				sb.Append('[').Append(label.text.Replace('\n', ' ')).Append(']');
			}
		}
	}

	private static void Check(bool ok, string message)
	{
		if (!ok)
		{
			throw new System.InvalidOperationException(message);
		}
	}
}
