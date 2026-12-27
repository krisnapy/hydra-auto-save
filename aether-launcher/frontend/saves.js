const $ = id => document.getElementById(id);
const call = (action, args = {}) => window.__TAURI__.core.invoke("saves", { action, ...args });
const row = (tag, text, css) => {
  const node = document.createElement(tag);
  node.textContent = text;
  if (css) node.className = css;
  return node;
};
let settings = {};
let poll;
let loginId = 0;
const listeners = new Set();

async function refresh(notify = true) {
  settings = await call("settings");
  $("backupPath").textContent = settings.folder ? settings.folder + "/AetherBackups" : "Pilih folder untuk mulai mencadangkan save.";
  $("connection").textContent = settings.connected ? (settings.pending ? settings.pending+" tertunda" : "Terhubung") : "Belum terhubung";
  $("driveState").textContent = settings.connected
    ? "Terhubung · Backup baru juga diunggah ke OneDrive." + (settings.pending ? " " + settings.pending + " unggahan tertunda." : "")
    : "Opsional · Gunakan akun Microsoft pribadi. Backup lokal tetap bisa digunakan tanpa login.";
  $("locateDrive").hidden=!settings.connected;
  if(!settings.connected)$("drivePath").textContent="OneDrive/Apps/[folder aplikasi]/Aether-[ID game]-[versi].aev";
  $("connect").textContent = settings.connected ? "Putuskan koneksi" : "Hubungkan OneDrive";
  if (notify) for (const fn of listeners) fn();
}
async function action(button, status, label, fn) {
  button.disabled = true;
  status.textContent = label;
  try {
    status.textContent = (await fn()) || "";
  } catch (error) {
    status.textContent = String(error);
  } finally {
    button.disabled = false;
  }
}
function stopLogin() {
  clearTimeout(poll);
  loginId++;
  $("login").hidden = true;
  $("connect").hidden = false;
  $("deviceCode").textContent = "";
}
function watch(id, wait) {
  poll = setTimeout(async () => {
    try {
      const reply = await call("poll");
      if (id !== loginId) return;
      if (reply.wait) return watch(id, reply.wait);
      stopLogin();
      await refresh();
      $("settingsStatus").textContent = "OneDrive terhubung.";
    } catch (error) {
      if (id === loginId) {
        stopLogin();
        $("settingsStatus").textContent = String(error);
      }
    }
  }, wait * 1000);
}
export async function setupSaves() {
  if (!window.__TAURI__?.core || !navigator.userAgent.includes("Linux")) return;
  const status = $("settingsStatus");
  $("saveSettings").hidden = false;
  $("saveSettings").ontoggle = () => {
    if ($("saveSettings").open) refresh(false).catch(error => {status.textContent = String(error);});
  };
  $("locateDrive").onclick=()=>action($("locateDrive"),status,"Memeriksa folder…",async()=>{
    $("drivePath").textContent=await call("drivePath");
    return "Nama file setiap backup tersedia di daftar versi OneDrive game.";
  });
  $("choose").onclick = () => action($("choose"), status, "Memilih folder…", async () => {
    await call("choose");
    await refresh();
  });
  $("connect").onclick = () => action($("connect"), status, "Menghubungi OneDrive…", async () => {
    if (settings.connected) {
      await call("disconnect");
      return refresh();
    }
    const reply = await call("connect");
    $("deviceCode").textContent = reply.code;
    $("loginUrl").textContent = reply.url;
    $("connect").hidden = true;
    $("login").hidden = false;
    watch(++loginId, reply.wait);
    return "Masukkan kode ini hanya di halaman Microsoft. Menunggu persetujuan…";
  });
  $("openLogin").onclick = () => action($("openLogin"), status, "Membuka browser…", () => call("open"));
  $("cancelLogin").onclick = () => {
    stopLogin();
    action($("cancelLogin"), status, "", async () => { await call("cancel"); await refresh(); });
  };
  try { await refresh(); } catch (error) { status.textContent = String(error); }
}
export function resetSaves() { listeners.clear(); }
function versionLabel(name) {
  const safe = name.startsWith("s");
  const date = Number(name.slice(safe ? 1 : 0).split("-")[0]);
  return (safe ? "Pengaman · " : "") + new Date(date).toLocaleString("id-ID") + " · " + name.slice(-10,-4);
}
export function savePanel(card, id, locations) {
  const box = row("details", "", "save-panel");
  const status = row("p", "", "play-state");
  status.setAttribute("role", "status");
  const body = row("div", "", "save-body");
  box.append(row("summary", "Backup dan pemulihan"), body, status);
  card.append(box);
  let root = locations.length === 1 ? locations[0].directory : "";
  let history;
  let busy = false;
  let epoch = 0;
  const invoke = (cmd, name) => call(cmd, { id, path: root, name });
  function btn(parent, label, fn, disabled = false) {
    const node = row("button", label);
    node.disabled = disabled;
    node.onclick = async () => {
      if (busy) return;
      busy = true;
      body.inert = true;
      await action(node, status, "Memproses…", fn);
      busy = body.inert = false;
    };
    parent.append(node);
    return node;
  }
  async function load() {
    const token = ++epoch;
    if (!settings.folder) {
      const link = row("a", "Atur folder backup lokal");
      link.href = "#saveSettings";
      link.onclick = () => { $("saveSettings").dispatchEvent(new Event("show-settings")); };
      body.replaceChildren(link);
      return;
    }
    const data = await invoke("history");
    if (epoch !== token) return;
    history = data;
    if (!root && locations.some(l => l.directory === data.auto)) root = data.auto;
    draw();
  }
  function renderVersions(parent, names, cloud) {
    parent.replaceChildren();
    if (!names.length) {
      parent.append(row("p", "Belum ada backup."));
      return;
    }
    const versions = row("select", "");
    versions.setAttribute("aria-label", cloud ? "Versi OneDrive" : "Versi lokal");
    for (const name of names) {
      const pending = history.pending.includes(name) ? " · Tertunda" : "";
      const option = row("option", versionLabel(name) + pending);
      option.value = name;
      versions.append(option);
    }
    parent.append(versions);
    if(cloud && history.cloudPrefix){
      const filename=row("code","","play-path");
      versions.addEventListener("change",()=>{filename.textContent=history.cloudPrefix+versions.value;});
      filename.textContent=history.cloudPrefix+versions.value;
      parent.append(filename);
    }
    if (cloud) {
      const download = btn(parent, "Unduh ke lokal", () => change("download", versions.value));
      versions.onchange = () => {
        download.disabled = history.names.includes(versions.value);
        download.textContent = download.disabled ? "Sudah di lokal" : "Unduh ke lokal";
      };
      versions.onchange();
      return;
    }
    btn(parent, "Pulihkan", async () => {
      const name = versions.value;
      const dialog = $("restoreDialog");
      $("restoreTarget").textContent = versionLabel(name) + " → " + root;
      dialog.returnValue = "";
      const confirmed = new Promise(resolve => dialog.addEventListener("close", () => resolve(dialog.returnValue === "yes"), { once:true }));
      dialog.showModal();
      if (await confirmed) return change("restore", name);
    }, !root);
    if (settings.connected) {
      const upload = btn(parent, "Unggah", () => change("upload", versions.value));
      versions.onchange = () => {
        upload.hidden = versions.value.startsWith("s");
        upload.textContent = history.pending.includes(versions.value) ? "Coba lagi" : "Unggah";
      };
      versions.onchange();
    }
  }
  async function change(cmd, name) {
    const message = await invoke(cmd, name);
    if (cmd === "backup" || cmd === "upload") await refresh(false);
    await load();
    return message;
  }
  function draw() {
    body.replaceChildren();
    if (!locations.length) body.append(row("p", "Buat save pertama, tutup game dan periksa ulang sebelum memulihkan."));
    if (locations.length > 1) {
      const pick = row("select", "");
      pick.setAttribute("aria-label", "Profil dan folder save");
      const first = row("option","Pilih profil atau folder save");
      first.value = "";
      pick.append(first);
      for (const loc of locations) {
        const option = row("option", (loc.profile ? loc.profile + " · " : "") + loc.directory);
        option.value = loc.directory;
        pick.append(option);
      }
      pick.value = root;
      pick.onchange = () => {root = pick.value; status.textContent = ""; draw();};
      body.append(pick);
    }
    if (root) {
      body.append(row("code", root, "play-path"),row("p","Pastikan ini folder save yang benar. Tutup game sebelum backup atau pemulihan."));
      const tools = row("div", "", "save-row");
      btn(tools,"Backup sekarang", () => change("backup"));
      {
        const on = history.auto === root;
        btn(tools, on ? "Matikan backup otomatis" : "Backup otomatis setelah game ditutup", () => change(on ? "off" : "auto"));
        if (history.auto) body.append(row("p","Backup otomatis aktif · " + history.auto));
      }
      body.append(tools);
    }
    const local = row("div", "", "save-row");
    body.append(row("strong", "Riwayat lokal"), local);
    renderVersions(local, history.names, false);
    if (settings.connected) {
      const remote = row("div", "", "save-row");
      body.append(row("strong", "OneDrive"), remote);
      btn(remote, "Lihat versi OneDrive", async () => renderVersions(remote, await invoke("cloud"), true));
    }
  }
  const refreshPanel = () => {
    if (box.open) load().catch(error => {status.textContent = String(error);});
  };
  listeners.add(refreshPanel);
  box.ontoggle = refreshPanel;
  card.addEventListener("game-finished",refreshPanel);
}
