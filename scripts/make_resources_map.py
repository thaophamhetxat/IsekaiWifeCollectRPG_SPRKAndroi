#!/usr/bin/env python3
r"""Tao resources-map.json, ban 2.

Ban 1 sai cho: ResourceManager KHONG nam trong sprk-ggm.unity3d
(file nay chi co AssetBundle / Material / MonoScript, do repack chi
liet ke MonoScript vao do). ResourceManager goc nam trong file
`globalgamemanagers` (khong co duoi .assets) cua player Windows:
  F:\KingsRaidLocal\sprk-client\King's Raid_Data\globalgamemanagers

Ban 2 lam dung nhu repack_content.py goc, chi bo qua buoc
build_shader_bundle (vi shader_pids da co san trong shader-map.json):
  1. Doc globalgamemanagers (goc) -> BuildSettings (scenes) + ResourceManager
  2. Doc globalgamemanagers.assets, resources.assets, sharedassets*.assets,
     level* trong King's Raid_Data -> bang win_shaders (fname, pid) -> ten shader
  3. relocate: (globalgamemanagers.assets,1), (resources.assets,1),
     (sharedassets0.assets,2) neu pid da ton tai -> max+1
  4. resolve() y nhu goc, dung shader_pids tu shader-map.json (244 muc)
  5. Ghi resources-map.json + shader-map.json vao bootstrap/content

Cach chay (cmd, o F:\KingsRaidLocal\sprk):
  python make_resources_map.py
"""
import argparse
import json
import sys
from pathlib import Path

SHADER_CAB = "CAB-sprkshaders"
GGM_CAB = "CAB-sprkggm"
RES_CAB = "CAB-sprkres"
BUILTIN_EXTRA = "Resources/unity_builtin_extra"
BUILTIN_SHADER_IDS = {"Unlit/Texture": 10752, "Unlit/Transparent": 10750}


def arc(cab, node=None):
    return f"archive:/{cab}/{node or cab}"


def shader_name(o):
    """Lay ten shader tu object Shader cua UnityPy."""
    try:
        tree = o.read_typetree()
    except Exception:
        return getattr(o, "name", None)
    if isinstance(tree, dict):
        pf = tree.get("m_ParsedForm")
        if isinstance(pf, dict) and pf.get("m_Name"):
            return pf["m_Name"]
        if tree.get("m_Name"):
            return tree["m_Name"]
    return getattr(o, "name", None)


def load_serialized(env):
    """UnityPy.load tra ve env.files -> BundleFile, lay SerializedFile co .objects.
    UnityPy 1.25 co nhieu dang tra ve khac nhau tuy file la bundle hay
    serialized truc tiep, nen thu lan luot moi cach."""
    _files = getattr(env, "files", []) or []
    # UnityPy 1.25: env.files la LIST, khong phai dict
    _file_list = list(_files.values()) if isinstance(_files, dict) else list(_files)
    print(f"  debug load: files={_file_list} "
          f"objects={len(getattr(env, 'objects', []) or [])}")
    for f in _file_list:
        if f is None:
            continue
        files = getattr(f, "files", None)
        if isinstance(files, dict):
            for v in files.values():
                if v is not None and hasattr(v, "objects"):
                    return v
        if hasattr(f, "objects"):
            return f
    # env.file (mot file don) hoac assets_file cua object dau tien
    f = getattr(env, "file", None)
    if f is not None and hasattr(f, "objects"):
        return f
    objs = list(getattr(env, "objects", []) or [])
    if objs:
        sf = getattr(objs[0], "assets_file", None)
        if sf is not None and hasattr(sf, "objects"):
            return sf
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--windows-data", default=r"F:\KingsRaidLocal\sprk-client\King's Raid_Data")
    ap.add_argument("--content", default=r"F:\KingsRaidLocal\sprk-android\bootstrap\content")
    ap.add_argument("--shader-map", default=r"F:\KingsRaidLocal\sprk\client\android\HybridBootstrap\content\shader-map.json")
    args = ap.parse_args()

    win = Path(args.windows_data)
    content = Path(args.content)
    shader_map_path = Path(args.shader_map)
    out_path = content / "resources-map.json"

    if not shader_map_path.is_file():
        print(f"KHONG THAY {shader_map_path} - chay git pull trong F:\\KingsRaidLocal\\sprk roi chay lai")
        return 1
    shader_pids = json.loads(shader_map_path.read_text(encoding="utf-8"))
    print(f"shader-map: {len(shader_pids)} shaders")

    import UnityPy

    # 1. globalgamemanagers goc
    ggm_path = win / "globalgamemanagers"
    if not ggm_path.is_file():
        print(f"KHONG THAY {ggm_path}")
        return 1
    ggm_env = UnityPy.load(str(ggm_path))
    ggm_sf = load_serialized(ggm_env)
    # Doc BuildSettings + ResourceManager qua env.objects (on dinh hon .objects)
    build = res_mgr = None
    for o in list(getattr(ggm_env, "objects", []) or []):
        if o.type.name == "BuildSettings":
            build = o.read_typetree()
        elif o.type.name == "ResourceManager":
            res_mgr = o.read_typetree()
            if ggm_sf is None:
                ggm_sf = getattr(o, "assets_file", None)
    if ggm_sf is None:
        print("KHONG LAY DUOC SerializedFile (externals rong, van thu tiep)")
        class _Empty:
            externals = []
            objects = {}
        ggm_sf = _Empty()
    if res_mgr is None:
        print("KHONG TIM THAY ResourceManager trong globalgamemanagers goc")
        print("Cac object:", sorted({o.type.name for o in ggm_sf.objects.values()}))
        return 1
    scenes = []
    if build:
        scenes = [Path(s).stem for s in build.get("scenes", [])]
    print(f"scenes: {scenes}")

    # 2. win_shaders + relocate, doc cac file .assets / level
    names = ["globalgamemanagers.assets", "resources.assets"]
    for i in range(len(scenes)):
        names.append(f"sharedassets{i}.assets")
        names.append(f"level{i}")
    win_shaders = {}
    files = {}
    for n in names:
        p = win / n
        if not p.is_file():
            continue
        try:
            env2 = UnityPy.load(str(p))
            sf = load_serialized(env2)
        except Exception as e:
            print(f"bo qua {n}: {e}")
            continue
        files[n] = sf
        # Dung env.objects de lay Shader, khong phu thuoc sf.objects
        pids = []
        for o in list(getattr(env2, "objects", []) or []):
            pids.append(o.path_id)
            if o.type.name == "Shader":
                nm = shader_name(o)
                if nm:
                    win_shaders[(n, o.path_id)] = nm
        files[n + ":pids"] = pids
    print(f"win_shaders: {len(win_shaders)} shader Windows")

    relocate = {}

    def reserve(name, pid):
        pids = files.get(name + ":pids", [])
        if pid in pids:
            relocate[(name, pid)] = max(pids) + 1

    reserve("globalgamemanagers.assets", 1)
    reserve("resources.assets", 1)
    reserve("sharedassets0.assets", 2)

    def target_of(name):
        n = name.split("/")[-1].lower()
        if n == "globalgamemanagers.assets":
            return arc(GGM_CAB)
        if n == "resources.assets":
            return arc(RES_CAB)
        if n.startswith("sharedassets") and n.endswith(".assets"):
            i = int(n[len("sharedassets"):-len(".assets")])
            if i < len(scenes):
                return arc(f"BuildPlayer-{scenes[i]}", f"BuildPlayer-{scenes[i]}.sharedAssets")
        return None

    # externals cua globalgamemanagers: UnityPy 1.25 co the de o .externals,
    # .external_files, hoac trong assets_file cua tung object
    _exts = None
    for _src_name, _src in [("ggm_sf", ggm_sf),
                            ("ggm_env.objects[0].assets_file",
                             getattr(list(getattr(ggm_env, "objects", []) or [None])[0], "assets_file", None))]:
        if _src is None:
            continue
        print(f"  debug externals src={_src_name} attrs={[a for a in dir(_src) if 'extern' in a.lower()]}")
        for _attr in ("externals", "external_files"):
            _v = getattr(_src, _attr, None)
            print(f"  debug externals {_src_name}.{_attr} = {_v}")
            if _v:
                _exts = _v
                break
        if _exts:
            break
    if _exts is None:
        print("  debug: externals la None, dung danh sach mac dinh tu file Windows")
        # Thu tu external thuong gap trong globalgamemanagers cua Unity 6:
        # 0=self, sau do resources.assets, sharedassets*.assets, ...
        _exts = []
    ggm_ext = ["globalgamemanagers"] + [getattr(e, "path", str(e)).split("/")[-1] for e in _exts]

    def resolve(p):
        if not isinstance(p, dict):
            return None
        fid = p.get("m_FileID", 0)
        if fid >= len(ggm_ext):
            return None
        fname = ggm_ext[fid]
        sname = win_shaders.get((fname, p.get("m_PathID", 0)))
        if sname is not None:
            if sname in shader_pids:
                return {"file": arc(SHADER_CAB), "pathID": shader_pids[sname]}
            if sname in BUILTIN_SHADER_IDS:
                return {"file": BUILTIN_EXTRA, "pathID": BUILTIN_SHADER_IDS[sname]}
            return None
        target = target_of(fname) or fname
        return {"file": target, "pathID": relocate.get((fname, p.get("m_PathID", 0)), p.get("m_PathID", 0))}

    entries, dropped = [], 0
    container = res_mgr.get("m_Container", [])
    items = container.items() if isinstance(container, dict) else container
    for path, p in items:
        r = resolve(p)
        if r is None:
            dropped += 1
            continue
        entries.append({"path": path, **r})

    deps = []
    for d in res_mgr.get("m_DependentAssets", []) or []:
        if not isinstance(d, dict):
            continue
        o = resolve(d.get("m_Object", {}))
        if o is None:
            continue
        ds = [x for x in (resolve(q) for q in d.get("m_Dependencies", []) or []) if x is not None]
        deps.append({"object": o, "dependencies": ds})

    data = {
        "container": entries,
        "dependents": deps,
        "shaders": [{"name": n, "file": arc(SHADER_CAB), "pathID": pid}
                    for n, pid in sorted(shader_pids.items())],
    }
    content.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(data, indent=0), encoding="utf-8")
    (content / "shader-map.json").write_text(
        json.dumps(shader_pids, indent=0, sort_keys=True), encoding="utf-8")

    print(f"resources map: {len(entries)} entries ({dropped} dropped), {len(deps)} dependency lists")
    print(f"da ghi {out_path}")
    print(f"da ghi {content / 'shader-map.json'}")
    print("Buoc tiep: python client/android/dev.py assets")
    return 0


if __name__ == "__main__":
    sys.exit(main())
