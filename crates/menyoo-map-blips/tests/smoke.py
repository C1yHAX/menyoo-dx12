"""Exercise the release DLL with a fake Menyoo host on 64-bit Windows."""

import ctypes as c
import os
from pathlib import Path

# Optional read-only check of the game build. Never execute the title here.
IMAGE = None
if os.getenv("MENYOO_TEST_GAME"):
    import pefile
    IMAGE = pefile.PE(os.environ["MENYOO_TEST_GAME"], fast_load=True)


DLL = Path(__file__).resolve().parents[3] / "target/release/menyoo_map_blips.dll"
U32, PTR, SIZE, STR = c.c_uint32, c.c_void_p, c.c_size_t, c.c_char_p
Toggle = c.CFUNCTYPE(None, c.c_bool, SIZE)


class Info(c.Structure):
    _fields_ = [("api_version", U32), ("name", STR), ("version", STR),
                ("author", STR), ("description", STR)]


def exercise(dll, version, mode, game="none"):
    # Exact v5/v6 table sizes, with zero-based slots from MenyooPluginApi.
    count = {5: 33, 6: 35}[version]

    class Api(c.Structure):
        _fields_ = [("api_version", U32), ("struct_size", U32), ("slots", PTR * count)]

    menus, toggles, logs, unexpected, reads = [], [], [], [], []

    def read(addr, out, length):
        reads.append(addr)
        if game == "image":
            # Serve only code fingerprints. No runtime manager exists on disk.
            if length not in (18, 64):
                return False
            data = IMAGE.get_data(addr - 0x140000000, length)
            if len(data) != length:
                return False
            c.memmove(out, data, length)
        else:
            c.memset(out, 0, length)
        return True

    caps = ('{"mode":"%s","hook_installed":false,"features":[],"actions":[]}' % mode).encode()

    def capabilities(buf, capacity):
        if buf and capacity:
            c.memmove(buf, caps, min(len(caps), capacity))
        return len(caps)

    def submenu(title, desc):
        menus.append(title)
        return len(menus)

    def toggle(parent, label, desc, initial, callback, data):
        toggles.append((parent, label, initial, callback, data))
        return len(toggles)

    # Keep ctypes callbacks alive until shutdown, including across ticks.
    unused = c.CFUNCTYPE(c.c_uint64)(lambda: unexpected.append(True) or 0)
    callbacks = {
        0: c.CFUNCTYPE(None, U32, STR)(lambda level, msg: logs.append(msg)),
        1: c.CFUNCTYPE(None, STR, STR, STR)(lambda *args: None),
        2: c.CFUNCTYPE(c.c_uint64)(lambda: 0x140000000 if game != "none" else 0),
        3: c.CFUNCTYPE(c.c_uint64, STR)(lambda key: 0),
        4: c.CFUNCTYPE(c.c_bool, c.c_uint64, PTR, SIZE)(read),
        6: c.CFUNCTYPE(c.c_uint64)(lambda: 0x20000 if game != "none" else 0),
        10: c.CFUNCTYPE(U32, STR, STR)(submenu),
        11: c.CFUNCTYPE(U32, U32, STR, STR, PTR, SIZE)(lambda *args: 100),
        12: c.CFUNCTYPE(U32, U32, STR, STR, c.c_bool, PTR, SIZE)(toggle),
        14: c.CFUNCTYPE(U32, U32, STR, STR)(lambda *args: 2),
        30: c.CFUNCTYPE(c.c_int32, STR, PTR)(lambda *args: -3 if mode == "online" else -1),
        32: c.CFUNCTYPE(SIZE, PTR, SIZE)(capabilities),
    }
    api = Api(version, c.sizeof(Api))
    for slot in range(count):
        api.slots[slot] = c.cast(callbacks.get(slot, unused), PTR)

    info = Info()
    result = dll.menyoo_plugin_init(c.byref(api), c.byref(info))
    if mode == "online":
        assert result != 0 and not menus and not toggles, (result, menus, logs)
    else:
        assert result == 0, (result, logs)
        try:
            assert 0 < info.api_version <= version, info.api_version
            assert info.version == b"0.2.0"
            assert menus and menus[0] == b"Map Blips", menus
            switches = [item for item in toggles if item[0] == 1]
            assert [v[1] for v in switches] == [b"Kartenblips anzeigen", b"Weitere Ortshinweise", b"Fundorte", b"Geheimnisse"]
            assert len(toggles) >= 32, "Missing category controls"
            dll.menyoo_plugin_tick()
            assert not reads, "Disabled plugin read game data"
            for _, _, initial, callback, data in switches:
                assert not initial and callback
                for enabled in (True, False):
                    Toggle(callback)(enabled, data)
                    dll.menyoo_plugin_tick()
            if game == "image":
                # Twenty-two build checks once, one manager read per enabled switch.
                assert len(reads) == 26 and any(b'Karte noch nicht bereit' in msg for msg in logs), logs
            elif game == "wrong":
                assert reads and any(b'nicht unterst' in msg for msg in logs), logs
            else:
                assert not reads
        finally:
            dll.menyoo_plugin_shutdown()
    assert not unexpected, "Unexpected host call without a game"
    print(f"ABI {version}, {mode}, game={game} OK")


if __name__ == "__main__":
    assert c.sizeof(PTR) == 8, "Use 64-bit Python"
    plugin = c.CDLL(str(DLL))
    plugin.menyoo_plugin_init.argtypes = [PTR, c.POINTER(Info)]
    plugin.menyoo_plugin_init.restype = c.c_int32
    for fn in (plugin.menyoo_plugin_tick, plugin.menyoo_plugin_shutdown):
        fn.argtypes, fn.restype = [], None
    for abi in (5, 6):
        for build in ("trainer", "online", "both"):
            exercise(plugin, abi, build)
        exercise(plugin, abi, "trainer", game="wrong")
        if IMAGE:
            exercise(plugin, abi, "trainer", game="image")
