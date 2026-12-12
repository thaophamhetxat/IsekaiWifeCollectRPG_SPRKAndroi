using System;
using NGame2.NUI;
using NGame2.NUI.NManager;
using UnityEngine;

/// <summary>Registers the room with the lobby's window system (depth order, back key).</summary>
public sealed class SprkHomeManagement : BaseManagement<SprkHomeManagement>
{
	private sealed class Prefab : IWindowPrefab
	{
		public SprkHomeWindow Instance;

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

	private Prefab prefab;

	protected override void Awake()
	{
		base.Awake();
		prefab = new Prefab();
		_wrapperDictionary.Add(typeof(SprkHomeWindow), new PrefabWrapper
		{
			Prefab = prefab,
			InstancingAction = Build
		});
	}

	public SprkHomeWindow Window()
	{
		_wrapperDictionary[typeof(SprkHomeWindow)].Instantiate();
		return prefab.Instance;
	}

	private IWindow Build()
	{
		if (prefab.Instance == null)
		{
			try
			{
				prefab.Instance = SprkHomeWindow.Build();
			}
			catch (Exception ex)
			{
				Debug.LogError("SPRK home: the room could not be built: " + ex);
				return null;
			}
			prefab.Instance.InitFromManagement(prefab, ManagementWrapper);
			MakeDirty();
		}
		return prefab.Instance;
	}
}
