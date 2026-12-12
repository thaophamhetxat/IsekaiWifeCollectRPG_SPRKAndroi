using System;
using NGame2.NUI;
using NGame2.NUI.NManager;
using UnityEngine;

/// <summary>Registers the room and Lễ đường with the lobby's window system (depth order, back key).</summary>
public sealed class SprkHomeManagement : BaseManagement<SprkHomeManagement>
{
	private sealed class Prefab : IWindowPrefab
	{
		public SprkInnWindow Instance;

		public Func<SprkInnWindow> Create;

		public IWindow WindowRaw => Instance != null ? Instance : null;

		public bool IsOpen()
		{
			return Instance != null && Instance.IsOpen();
		}

		public void CloseWindow()
		{
			if (Instance != null)
			{
				Instance.Close();
			}
		}

		public void ReleaseWindow()
		{
			if (Instance != null)
			{
				Instance.Close2(immediately: true);
				UnityEngine.Object.Destroy(Instance.gameObject);
				Instance = null;
			}
		}
	}

	protected override void Awake()
	{
		base.Awake();
		Register(SprkInnWindow.Build<SprkHomeWindow>);
		Register(SprkInnWindow.Build<SprkWeddingWindow>);
	}

	private void Register<T>(Func<T> create) where T : SprkInnWindow
	{
		Prefab prefab = new Prefab { Create = create };
		_wrapperDictionary.Add(typeof(T), new PrefabWrapper
		{
			Prefab = prefab,
			InstancingAction = () => Build(prefab)
		});
	}

	public T Window<T>() where T : SprkInnWindow
	{
		PrefabWrapper wrapper = _wrapperDictionary[typeof(T)];
		wrapper.Instantiate();
		return (T)((Prefab)wrapper.Prefab).Instance;
	}

	private IWindow Build(Prefab prefab)
	{
		if (prefab.Instance == null)
		{
			try
			{
				prefab.Instance = prefab.Create();
			}
			catch (Exception ex)
			{
				Debug.LogError("SPRK home: the window could not be built: " + ex);
				return null;
			}
			prefab.Instance.InitFromManagement(prefab, ManagementWrapper);
			MakeDirty();
		}
		return prefab.Instance;
	}
}
