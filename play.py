# Saves a structure in the real game and prints what happened to its file: names, modes and hashes only.
import hashlib, json, os, pathlib, re, subprocess, sys, time
bins, resources, scratch = (pathlib.Path(a).resolve() for a in sys.argv[1:4])
sock = scratch / "ctl.sock"
def ctl(*args, check=True, timeout=400):
    r = subprocess.run([bins / "horizon-ctl", "--socket", sock, *map(str, args)], capture_output=True, text=True, timeout=timeout)
    text = (r.stdout + r.stderr).strip()
    if check and r.returncode: raise SystemExit(f"ctl {args}: {text[-3000:]}")
    return text
def launch():
    print("launch:", ctl("launch", "--game", bins / "horizon-client", "--world", "W", "--creative", "--seed", "1", "--offscreen", "--wait",
                         "--resources", resources, "--game-dir", scratch / "game")[:300], flush=True)
    ctl("wait-ready", 300)
def cmd(text):
    print("cmd", text[:60], "->", ctl("command", text)[:200], flush=True); time.sleep(.6)
def stand():
    for _ in range(8):
        cmd("tp @s 0.5 151 2.5 180 30"); cmd("fill -3 150 -3 9 150 9 stone"); cmd("tp @s 0.5 151 2.5 180 30"); time.sleep(1.5)
        text = ctl("state"); pos = re.search(r'"(?:pos|position)":\s*(\[[^]]*\]|\{[^}]*\})', text)
        print("at", pos and pos.group(1), flush=True)
        if pos and re.search(r"\b15[0-2]\.", pos.group(1)): return
launch()
print(ctl("resume", check=False)[:200])
cmd("gamerule advance_time false"); cmd("gamemode creative")
stand()
def blocks(kind): cmd(f"fill 1 151 0 3 151 0 {kind}")
blocks("gold_block")
cmd('setblock 0 151 0 structure_block[mode=save]{mode:"SAVE",name:"demo:house/small",posX:1,posY:0,posZ:0,sizeX:3,sizeY:1,sizeZ:1,ignoreEntities:1b,rotation:"NONE",mirror:"NONE",integrity:1.0f,author:"x",metadata:""}')
world = None
def folder():
    global world
    if world is None:
        found = [p for p in (scratch).rglob("generated/demo/structures/house")]
        print("folders:", [str(p.relative_to(scratch)) for p in found]); world = found[0]
    return world
def sha(name):
    p = folder() / name
    return hashlib.sha256(p.read_bytes()).hexdigest()[:8] if p.exists() else None
def save(what):
    ctl("interact", 0, 151, 0); time.sleep(1.5)
    ctl("click-button", "SAVE"); time.sleep(2)
    last = ctl("messages", 1)
    screen = ctl("screen", check=False)[:120]
    print(f"\n## {what}\nchat: {last}\nsmall.nbt {sha('small.nbt')} mode {oct((folder()/'small.nbt').stat().st_mode & 0o777)}"
          f"  before.nbt {sha('before.nbt')}\nscreen: {screen}", flush=True)
print("uid", os.getuid(), "umask", oct(os.umask(0o022)))
save("1 gold, first save")
small, before = folder() / "small.nbt", folder() / "before.nbt"
os.link(small, before); small.chmod(0o600)
blocks("diamond_block"); save("2 diamond, over a file with mode 600 that has a second name")
blocks("emerald_block"); (folder() / "small.nbt_new").mkdir(); save("3 emerald, a folder in the way of the new file: must fail")
(folder() / "small.nbt_new").rmdir(); small.chmod(0o444); save("4 emerald, the file may not be written: must fail")
small.chmod(0o600); folder().chmod(0o300); h = folder()
ctl("interact", 0, 151, 0); time.sleep(1.5); ctl("click-button", "SAVE"); time.sleep(2)
last = ctl("messages", 1); h.chmod(0o755)
print(f"\n## 5 emerald, the folder can't be listed: must save\nchat: {last}\nsmall.nbt {sha('small.nbt')} mode {oct(small.stat().st_mode & 0o777)}")
print("left in the folder:", sorted(p.name for p in h.iterdir()))
ctl("quit"); time.sleep(5)
launch(); stand()
cmd("place template demo:house/small 5 151 5"); time.sleep(1)
print("\n## 6 after a restart\n", ctl("blocks", 5, 151, 5, 7, 151, 5)); ctl("quit")
print("\n## log lines about structures")
for log in sorted(set(scratch.rglob("*.log"))):
    for line in log.read_text(errors="replace").splitlines():
        if "structure template" in line: print(line.replace(str(scratch), "<scratch>"))
