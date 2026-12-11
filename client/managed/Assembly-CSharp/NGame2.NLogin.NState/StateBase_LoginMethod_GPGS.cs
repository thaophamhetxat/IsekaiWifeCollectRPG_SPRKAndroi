using System.Collections;
using NGame2.NAccount;
using NGame2.NUI.NWindow;
using NShared;
using NVespa.NSingleton;

namespace NGame2.NLogin.NState;

public class StateBase_LoginMethod_GPGS : StateBase
{
	private enum LoginSuccessState
	{
		None,
		Success,
		Failed,
		DeleteID
	}

	private string _authenticateMsg;

	private string _loginId;

	private string _loginVerificationInfo = string.Empty;

	private string _delete_dt = string.Empty;

	private GetTokenData tokendata = new GetTokenData();

	private LoginSuccessState _loginSuccessState;

	private const float LoginWaitTimeSeconds = 10f;

	public override void OnBegin()
	{
		base.OnBegin();
		StartCoroutine(coEntry());
	}

	public override void OnEnd()
	{
		base.OnEnd();
		WaitingPopup.Close(this);
	}

	public override void ChainUpdate()
	{
		base.ChainUpdate();
	}

	public override void NextState()
	{
		base.NextState();
		WaitingPopup.Close(this);
		if (_loginSuccessState == LoginSuccessState.Failed)
		{
			LoginData.LastLoginMethod = LoginMethodType.None;
			StateOwner.SetNextState(new StateBase_SelectLoginMethod());
		}
		else if (_loginSuccessState == LoginSuccessState.Success)
		{
			StateOwner.SetNextState(new StateBase_LoginGameServer(_loginId, LoginMethodType.GooglePlus, _loginVerificationInfo));
		}
		else if (_loginSuccessState != LoginSuccessState.None)
		{
			ErrorAndQuit("Error Login GooglePlus");
		}
	}

	public override IEnumerator coRun()
	{
		if (UnityEngine.Application.platform == UnityEngine.RuntimePlatform.Android)
		{
			// Tắt Google Play Games SDK trên APK Offline Android; chuyển thẳng sang auto-login AccountID = 1.
			bool ok = false;
			string autoId = null;
			string autoTicket = null;
			yield return SprkAccounts.AutoLoginAndroidAccount1(delegate(bool success, string id, string ticket)
			{
				ok = success;
				autoId = id;
				autoTicket = ticket;
			});
			if (ok && !string.IsNullOrEmpty(autoId) && !string.IsNullOrEmpty(autoTicket))
			{
				_loginId = autoId;
				_loginVerificationInfo = autoTicket;
				_loginSuccessState = LoginSuccessState.Success;
			}
			else
			{
				_loginSuccessState = LoginSuccessState.Failed;
			}
			yield break;
		}
		WaitingPopup.Open(this);
		bool isloginfinish = false;
		GlobalAutoBehaviour<MasangLoginManager>.instance.GoogleLogin(delegate(bool issuccess, LoginSuccData data)
		{
			if (issuccess)
			{
				_loginId = data.id;
				_loginVerificationInfo = data.sessionid;
				_loginSuccessState = LoginSuccessState.Success;
			}
			else if (data != null)
			{
				_loginId = data.id;
				_delete_dt = data.sessionid;
				_loginSuccessState = LoginSuccessState.DeleteID;
			}
			else
			{
				_loginSuccessState = LoginSuccessState.Failed;
			}
			isloginfinish = true;
		});
		while (!isloginfinish)
		{
			yield return null;
		}
		if (_loginSuccessState != LoginSuccessState.DeleteID)
		{
			yield break;
		}
		bool isdeletpopupfinish = false;
		NGame2.NUI.NWindow.SignOutAccountRecoveryPopup.OpenGlobal(delegate
		{
			GlobalAutoBehaviour<MasangLoginManager>.instance.AccountSignOutCancel(delegate(bool isSuccess)
			{
				if (isSuccess)
				{
					GlobalAutoBehaviour<MasangLoginManager>.instance.AccessTokenLogin(delegate(bool issuccess, LoginSuccData logindata)
					{
						if (issuccess)
						{
							_loginId = logindata.id;
							_loginVerificationInfo = logindata.sessionid;
							_loginSuccessState = LoginSuccessState.Success;
						}
						isdeletpopupfinish = true;
					});
				}
				else
				{
					_loginSuccessState = LoginSuccessState.Failed;
					isdeletpopupfinish = true;
				}
			});
		}, delegate
		{
			_loginSuccessState = LoginSuccessState.Failed;
			isdeletpopupfinish = true;
		}, delegate
		{
			_loginSuccessState = LoginSuccessState.Failed;
			isdeletpopupfinish = true;
		}, _delete_dt);
		while (!isdeletpopupfinish)
		{
			yield return null;
		}
	}
}
