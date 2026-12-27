import {artwork, gameStats, loadPlaytimes, onPlaytime, setupMetadata} from "./metadata.js";
import {libraryView} from "./library.js";
import {setupSaves,resetSaves,savePanel} from "./saves.js";
const button = document.querySelector("#scan");
const feedback = document.querySelector("#feedback");
const results = document.querySelector("#results");

function element(tag, text, className) {
  const node = document.createElement(tag);
  node.textContent = text;
  if (className) node.className = className;
  return node;
}

const messages = {
  waiting_for_save: ["Menunggu save pertama", "Buka game, buat save, lalu periksa ulang."],
  unknown: ["Lokasi save belum ditemukan", "Jika game baru dipasang, buat save pertama lalu periksa ulang."],
  error: ["Folder gagal diperiksa", ""],
};

const controls = new Map();
let timer;
const runningGames = new Set();
function track(id, state) {
  if (state.running) runningGames.add(id);
  else if (runningGames.delete(id)) void loadPlaytimes();
  view.session(id,state.running);
  controls.get(id)?.(state);
  if (state.running && !timer && !document.hidden) timer = setTimeout(refreshSessions, 5000);
}

document.addEventListener("visibilitychange",()=>{
  if(document.hidden){clearTimeout(timer); timer=null;}
  else if(linux)void refreshSessions();
});
async function refreshSessions() {
  clearTimeout(timer);
  timer = null;
  try {
    const sessions = await window.__TAURI__.core.invoke("sessions");
    for (const [id, state] of Object.entries(sessions)) track(id, state);
  } catch (error) {
    feedback.textContent = "Status game tidak tersedia. " + String(error);
  }
}

function overlayPanel(id, installed, modes) {
  const steam = id.startsWith("steam-");
  const box = element("details", "", "overlay-panel");
  const summary = element("summary", "");
  const fields = element("div", "", "play-options");
  const help = element("p", "");
  const preview = element("code", "", "play-path");
  const key = "overlay:" + id;
  function select(label, values, pref) {
    const field = element("label", label);
    const input = element("select", "");
    input.setAttribute("aria-label", label);
    for (const [value, title] of values) {
      const option = element("option", title);
      option.value = value;
      input.append(option);
    }
    const previous = localStorage.getItem(pref);
    if (values.some(([v]) => v === previous)) input.value = previous;
    input.onchange = () => { localStorage.setItem(pref, input.value); describe(); };
    field.append(input);
    fields.append(field);
    return input;
  }
  const mode = select(steam ? "Panduan opsi Steam" : "Overlay saat bermain", [
    ["0", "Nonaktif"], ["1", "Ringkas"], ["2", "Lengkap"],
  ], key);
  mode.disabled = !installed && !steam;
  const position = select("Posisi", [
    ["top-left", "Kiri atas"], ["top-right", "Kanan atas"],
    ["bottom-left", "Kiri bawah"], ["bottom-right", "Kanan bawah"],
  ], key + ":position");
  function describe() {
    const level = Number(mode.value);
    summary.textContent = "Overlay performa · " + (steam ? "Steam" : !installed ? "Perlu MangoHud" : ["Nonaktif", "Ringkas", "Lengkap"][level]);
    position.disabled = mode.disabled || !level;
    const metrics = "FPS, 99% FPS (1% low), waktu frame, penggunaan CPU dan GPU" +
      (level === 2 ? ", suhu, RAM, VRAM dan grafik waktu frame." : ".");
    help.textContent = metrics + " Shift kanan + F12 untuk tampil atau sembunyi.";
    preview.textContent = "";
    if (!installed) {
      help.textContent += " Pasang MangoHud di CachyOS, lalu pilih Periksa ulang. Untuk game 32-bit tambahkan lib32-mangohud.";
      preview.textContent = "sudo pacman -S mangohud";
    }
    if (steam) {
      help.textContent += level ? " Tambahkan opsi berikut di Steam › Properties › Launch Options. Sesuaikan jika sudah ada opsi lain." : "Untuk mematikan, hapus opsi MangoHud di Steam.";
      if (level) preview.textContent = "MANGOHUD_CONFIG=" + modes[level - 1] + ",position=" + position.value + " mangohud %command%";
    }
  }
  describe();
  box.append(summary, fields, help, preview);
  return {box, args: () => ({overlay: installed && !steam ? Number(mode.value) : 0, position:position.value})};
}

function launchControls(card, actions, settings, { id, choices, needs_runner, unavailable = [], mangohud, hud_modes }, installation) {
  const status = element("p", "", "play-state");
  status.setAttribute("role", "status");
  if (!choices.length) {
    status.textContent = needs_runner
      ? "Pasang umu-launcher atau Wine, lalu periksa ulang. UMU dapat mengunduh Proton saat pertama digunakan."
      : "File game belum ditemukan. Periksa isi folder dan akses partisi.";
    for (const file of unavailable) settings.append(element("code", file, "play-path"));
    card.querySelector(".game-heading").after(status);
    return;
  }
  const play = element("button", "▶  Mainkan", "play");
  actions.prepend(play);
  const pref = "launch:" + id;
  const saved = localStorage.getItem(pref);
  const previous = choices.find(c => c.key === saved) ?? choices[0];
  const options = element("div", "", "play-options");
  const path = element("code", "", "play-path");
  const note = element("p", "");
  function field(label) {
    const wrapper = element("label", label);
    const input = document.createElement("select");
    input.setAttribute("aria-label", label);
    wrapper.append(input);
    options.append(wrapper);
    return input;
  }
  function option(label, value) {
    const node = element("option", label);
    node.value = value;
    return node;
  }
  const files = field("Executable");
  const select = field("Runner");
  const unique = new Map(choices.map(c => [c.executable, c.bytes]));
  for (const [file, bytes] of unique) {
    const size = bytes >= 1048576
      ? (bytes / 1048576).toFixed(1) + " MiB"
      : (bytes / 1024).toFixed(1) + " KiB";
    const hint = file === choices[0].executable ? "Disarankan · " : "";
    files.append(option(hint + file + (bytes ? " · " + size : ""), file));
  }
  const manual = document.createElement("input");
  manual.type = "text";
  manual.placeholder = "Path lengkap atau relatif terhadap folder game";
  manual.setAttribute("aria-label", "Path executable manual");
  manual.spellcheck = false;
  manual.autocomplete = "off";
  const custom = "manual:" + id;
  const isManual = () => files.value === ":manual:";
  if (previous.executable) files.append(option("Masukkan path manual…", ":manual:"));
  manual.value = localStorage.getItem(custom) || "";
  files.value = previous.executable && saved === previous.key && manual.value ? ":manual:" : previous.executable;
  options.hidden = !previous.executable;
  const support = document.createElement("details");
  const prefix = element("code", "", "play-path");
  const explain = element("p", "");
  const install = element("button", "Pasang Visual C++ (vcrun2022)", "runtime");
  support.append(element("summary", "Prefix dan komponen Windows"), prefix, explain, install);
  const autoLabel = element("label", "");
  const auto = document.createElement("input");
  auto.type = "checkbox";
  auto.checked = localStorage.getItem("runtime:" + id) !== "off";
  auto.onchange = () => localStorage.setItem("runtime:" + id, auto.checked ? "on" : "off");
  autoLabel.append(auto, " Pasang otomatis komponen Wine yang diperlukan sebelum bermain");
  support.insertBefore(autoLabel, install);
  const selected = () => choices.find(c => c.key === select.value);
  function describe() {
    const current = selected();
    support.hidden = !current.prefix;
    prefix.textContent = current.prefix || "";
    autoLabel.hidden = install.hidden = !current.runtime;
    explain.textContent = current.runtime
      ? "Tutup game terlebih dahulu. Winetricks akan mengunduh dan memasang runtime Visual C++ di prefix ini."
      : "Runner ini tidak menyediakan Winetricks melalui Aether. Gunakan Wine atau UMU dengan GE-Proton atau UMU-Proton. Beralih keluarga runner dapat mengubah prefix.";
    manual.hidden = !isManual();
    const value = manual.value.trim();
    path.textContent = !isManual() ? current.path
      : !value ? "Masukkan path file di dalam folder game."
      : value.startsWith("/") ? value : installation + "/" + value;
    note.textContent = current.runner === "UMU · Proton otomatis"
      ? "UMU dapat mengunduh Proton saat pertama digunakan." : "";
  }
  function showRunners(preferred) {
    const available = isManual()
      ? [...new Map(choices.map(c => [c.runner, c])).values()]
      : choices.filter(c => c.executable === files.value);
    select.replaceChildren(...available.map(c => option(c.runner, c.key)));
    select.value = (available.find(c => c.key === preferred.key)
      ?? available.find(c => c.runner === preferred.runner) ?? available[0]).key;
    describe();
  }
  function remember() {
    localStorage.setItem(pref, select.value);
    localStorage.setItem(custom, isManual() ? manual.value.trim() : "");
    status.textContent = "";
    describe();
  }
  files.onchange = () => {
    if (isManual() && !manual.value) manual.value = selected().path;
    showRunners(selected());
    remember();
    if (isManual()) manual.focus();
  };
  manual.oninput = remember;
  select.onchange = remember;
  showRunners(previous);
  const hud = overlayPanel(id, mangohud, hud_modes);
  settings.append(options, manual, path, note, support, hud.box);
  card.querySelector(".game-heading").after(status);
  function busy(running) {
    play.disabled = manual.disabled = files.disabled = select.disabled = auto.disabled = install.disabled = running;
  }
  install.onclick = async () => {
    settings.close();
    busy(true);
    status.textContent = "Menyiapkan Winetricks…";
    try {
      track(id, await window.__TAURI__.core.invoke("install_vcredist", { key: select.value }));
    } catch (error) {
      track(id, { running: false, message: String(error) });
    }
  };
  let launched = false;
  let wasRunning = false;
  controls.set(id, ({ running, message }) => {
    if (wasRunning && !running && launched) { launched = false; card.dispatchEvent(new Event("game-finished")); }
    wasRunning = running;
    busy(running);
    play.textContent = running ? "Berjalan…" : "▶  Mainkan";
    status.textContent = message;
  });
  play.onclick = async () => {
    if (isManual() && !manual.value.trim()) {
      if (!settings.open) settings.showModal();
      manual.focus();
      return;
    }
    busy(true);
    status.textContent = "Menyiapkan game…";
    try {
      const args = {key: select.value, manualPath: isManual() ? manual.value.trim() : null};
      const hintKey = "vc-hint:" + selected().prefix + ":" + (args.manualPath || selected().path);
      let approveVc = false;
      if (auto.checked && selected().runtime && !localStorage.getItem(hintKey)
        && await window.__TAURI__.core.invoke("runtime_hint", args)) {
        const dialog = document.querySelector("#runtimeDialog");
        dialog.returnValue = "";
        const decision = new Promise(resolve => dialog.addEventListener("close", () => resolve(dialog.returnValue), {once:true}));
        dialog.showModal();
        const choice = await decision;
        if (!choice) return track(id, {running:false, message:"Peluncuran dibatalkan."});
        approveVc = choice === "yes";
        if (!approveVc) localStorage.setItem(hintKey, "skip");
      }
      const state = await window.__TAURI__.core.invoke("play", {...args, ...hud.args(), preventIdle:byId("preventIdle").checked, trayOnPlay:byId("trayOnPlay").checked, autoRuntime:auto.checked, approveVc});
      launched = state.running;
      if (launched) view.played(id);
      track(id, state);
    } catch (error) {
      track(id, { running: false, message: String(error) });
    }
  };
}

const byId = id => document.getElementById(id);
const linux = navigator.userAgent.includes("Linux") && window.__TAURI__?.core;
const library = (action,path,title) => linux.invoke("library",{action,path,title});
const manager = byId("libraryManager");
function renderLibrary({folders,files,hidden}) {
  const list = byId("manualList");
  list.replaceChildren();
  function entry(name, path, action) {
    const line = element("div","","save-row");
    const btn = element("button",action==="show"?"Tampilkan kembali":"Lupakan sumber");
    btn.type="button";
    btn.onclick=()=>changeLibrary(action,path);
    line.append(element("code",name,"play-path"),btn);
    list.append(line);
  }
  for (const folder of folders) entry(folder,folder,"forget");
  for (const [file,title] of Object.entries(files)) entry(title+" · "+file,file,"forget");
  for (const [id,name] of Object.entries(hidden)) entry("Disembunyikan · "+name,id,"show");
}
async function changeLibrary(action,path,title) {
  const status=byId("libraryStatus");
  status.textContent="";
  try {
    const data=await library(action,path,title);
    renderLibrary(data);
    if(action==="list")return;
    if(action==="add"||action==="folder")byId("libraryForm").reset();
    byId("gameTitle").hidden=byId("libraryKind").value==="folder";
    if(action==="add"||action==="folder"||action==="hide"){
      manager.close();
      byId("clear").click();
      view.navigate("library");
    }
    await scan();
    status.textContent=action==="forget"?"Sumber dilupakan. Game yang terdeteksi otomatis bisa tetap muncul.":"Pustaka diperbarui.";
    if(action==="hide")feedback.textContent+=" Game disembunyikan. Buka Kelola pustaka untuk menampilkannya kembali.";
  }catch(error){if(!manager.open)manager.showModal();status.textContent=String(error);status.scrollIntoView({block:"center"});}
}
if(linux){
  byId("gamePolicy").hidden=false;
  for (const key of ["preventIdle","trayOnPlay"]) {
    const input=byId(key);
    input.checked=localStorage.getItem(key)!=="off";
    input.onchange=()=>localStorage.setItem(key,input.checked?"on":"off");
  }
  byId("cloud").hidden=byId("manage").hidden=byId("add").hidden=false;
  byId("manage").onclick=byId("add").onclick=event=>{
    manager.showModal();
    if(event.currentTarget.id==="add"){
      byId("libraryKind").value="add";
      byId("gameTitle").hidden=false;
      byId("gameTitle").focus();
    }
    void changeLibrary("list");
  };
  byId("closeManager").onclick=()=>manager.close();
  const kind=byId("libraryKind"),path=byId("gameFile"),title=byId("gameTitle");
  kind.onchange=()=>{title.hidden=kind.value==="folder";path.value="";title.value="";};
  byId("browseGame").onclick=async()=>{
    try{
      const {folders:[selected]}=await library(kind.value==="folder"?"browseFolder":"browse");
      if(selected){path.value=selected;if(!title.value)title.value=selected.split("/").pop().replace(/\.exe$/i,"");}
    }catch(e){byId("libraryStatus").textContent=String(e);}
  };
  byId("libraryForm").onsubmit=e=>{e.preventDefault();void changeLibrary(kind.value,path.value,title.value);};
}

function gameCard({ launch, title, steam_app_id, store, installation, result }) {
  const card = element("article", "", "game");
  const heading = element("div", "", "game-heading");
  const identity = element("div", "", "game-identity");
  identity.append(element("p", store), element("h1", title));
  const actions = element("div", "", "game-actions");
  heading.append(identity, actions);
  card.append(heading);

  const settings = element("dialog", "", "game game-settings");
  const settingsTitle = element("h2", "Pengaturan game");
  settingsTitle.id = "game-settings-title";
  settings.setAttribute("aria-labelledby", settingsTitle.id);
  const close = element("button", "Tutup");
  close.onclick = () => settings.close();
  const settingsHeading = element("div", "", "game-settings-heading");
  settingsHeading.append(settingsTitle, close);
  settings.append(settingsHeading, element("p", title));
  const configure = element("button", "Pengaturan game", "game-configure");
  configure.setAttribute("aria-haspopup", "dialog");
  configure.onclick = () => settings.showModal();
  actions.append(configure);
  card.append(settings);

  if (installation || steam_app_id) {
    const path = element("p", installation ? "Folder game" : "Steam App ID", "detail");
    path.append(element("code", installation || steam_app_id, "play-path"));
    settings.append(path);
  }
  if (launch) launchControls(card, actions, settings, launch, installation);
  if (launch && linux) {
    const remove = element("button", "Hapus dari pustaka", "remove-game");
    remove.onclick = () => {
      settings.close();
      const dialog = byId("removeDialog");
      byId("removeTitle").textContent = "Hapus " + title + " dari pustaka?";
      dialog.returnValue = "";
      dialog.onclose = () => {
        if (dialog.returnValue === "yes") void changeLibrary("hide", launch.id, title);
        else if (settings.isConnected) settings.showModal();
      };
      dialog.showModal();
    };
    settings.append(remove);
  }
  const details = document.createElement("details");
  const summary = element("summary", "");
  details.append(summary);
  settings.append(details);
  if (launch) {
    savePanel(card, launch.id, result.locations || []);
    const checked = [...new Set([...(launch.save_checks || []), ...launch.choices.filter(c => c.prefix).map(c => c.prefix + "/drive_c/users")])];
    if (checked.length) {
      details.append(element("p", "Lokasi yang diperiksa", "detail"));
      for (const directory of checked) details.append(element("code", directory, "play-path"));
    }
    if (result.state !== "ready" && launch.save_checks?.length && !launch.id.startsWith("steam-")) {
      card.addEventListener("game-finished", () => {
        if (card.isConnected && !button.disabled && !document.querySelector("dialog[open]")) void scan();
      }, {once:true});
    }
    if (result.state !== "ready" && checked.length) {
      details.append(element("p", "Setelah progres tersimpan, tutup game lalu periksa lagi.", "detail"));
      const retry = element("button", "Cari ulang save", "runtime");
      retry.onclick = async () => {
        retry.disabled = true;
        await scan();
        document.getElementById(card.id)?.querySelector(".game-configure")?.click();
      };
      details.append(retry);
    }
    card.id = "game-" + launch.id;
  }
  if (result.state !== "ready") {
    const [label, description] = messages[result.state];
    summary.append(element("span", label, `status ${result.state}`));
    details.append(element("p", result.message ?? description, "detail"));
    return card;
  }

  const count = result.locations.length;
  const candidates = result.locations.every((location) => location.source === "candidate");
  const label = candidates ? `${count} kandidat lokasi` : `${count} lokasi ditemukan`;
  summary.append(element("span", label, candidates ? "status unknown" : "status ready"));
  const list = document.createElement("ul");
  list.className = "locations";
  for (const location of result.locations) {
    const item = document.createElement("li");
    const source = { manifest: "Ludusavi Manifest", steam_cloud: "Data Steam Cloud", candidate: "Perlu diverifikasi", game_rule: "Folder save" };
    const label = location.profile ? `Profil ${location.profile} · ${source[location.source]}` : source[location.source];
    item.append(element("span", label));
    item.append(element("code", location.directory));
    list.append(item);
  }
  details.append(list);
  return card;
}

async function scan() {
  button.disabled = true;
  results.setAttribute("aria-busy", "true");
  feedback.textContent = "Mendeteksi game…";
  try {
    const invoke = window.__TAURI__?.core?.invoke;
    if (!invoke) {
      feedback.textContent = "Buka Aether Launcher desktop untuk memeriksa folder save.";
      return;
    }
    const { supported, games } = await invoke("scan_save_locations");
    view.update(games);
    if (linux && !controls.size && games.length) void refreshSessions();
    if (!supported) {
      feedback.textContent = "Deteksi game dan lokasi save tersedia di Windows dan Linux.";
    } else if (!games.length) {
      feedback.textContent = "Belum ada game terdeteksi. Pastikan pustaka game bisa diakses.";
    } else {
      feedback.textContent = "";
    }
  } catch (error) {
    feedback.textContent = `Deteksi gagal. ${String(error)}`;
  } finally {
    results.setAttribute("aria-busy", "false");
    button.disabled = false;
  }
}

let viewUpdate;
onPlaytime(() => viewUpdate?.());
const view = libraryView(game => {
  controls.clear();
  resetSaves();
  if (game) {
    const card = gameCard(game);
    results.replaceChildren(card);
    const banner = element("div", "", "detail-art");
    card.querySelector(".game-heading").prepend(banner);
    artwork(game, banner, "banner");
    viewUpdate = gameStats(game, card);
  } else {
    results.replaceChildren();
    viewUpdate = undefined;
  }
  if (controls.size) void refreshSessions();
});
byId("saveSettings").addEventListener("show-settings",()=>view.navigate("backup"));
button.addEventListener("click", scan);
void scan();
void loadPlaytimes();

async function setupUpdates() {
  const api = window.__TAURI__;
  if (!api?.core?.invoke) return;
  const status = document.querySelector("#updateStatus");
  const channel = document.querySelector("#channel");
  const check = document.querySelector("#checkUpdate");
  const install = document.querySelector("#install");
  const later = document.querySelector("#later");
  const version = await api.core.invoke("launcher_version");
  document.querySelector("#version").textContent = "Aether " + version;
  channel.value = localStorage.getItem("channel") === "stable" ? "stable" : "alpha";
  let pending;
  function busy(value) {
    channel.disabled = check.disabled = install.disabled = later.disabled = value;
  }
  async function refresh(manual) {
    if (check.disabled) return;
    busy(true);
    install.hidden = later.hidden = true;
    status.textContent = "Memeriksa dan mengunduh update jika tersedia…";
    try {
      const report = await api.core.invoke("check_update", { channel: channel.value, manual });
      pending = report.available;
      const date = new Date(report.checked_at * 1000).toLocaleString("id-ID");
      const info = report.server === "0.0.0" ? "Kanal kosong" : "Server " + report.server;
      status.textContent = info + " · " + date + (report.cached ? " (cache)" : "") +
        (report.fallback_failed ? " · API cadangan gagal" : "") + " · " + (pending ? "Versi " + pending + " siap dipasang." : "Tidak ada versi lebih baru di kanal ini.");
      install.hidden = later.hidden = !pending;
      byId("preferences").classList.toggle("pending",!!pending);
    } catch (error) {
      status.textContent = "Update belum tersedia. " + String(error);
    } finally {
      busy(false);
    }
  }
  check.onclick = () => refresh(true);
  channel.onchange = () => {
    localStorage.setItem("channel", channel.value);
    void refresh(true);
  };
  later.onclick = () => {
    install.hidden = later.hidden = true;
    byId("preferences").classList.remove("pending");
    status.textContent = "Update ditunda. Pilih Cek update untuk melanjutkan.";
  };
  install.onclick = async () => {
    settings.close();
    busy(true);
    status.textContent = "Memverifikasi dan memasang update…";
    try {
      await api.core.invoke("install_update", { version: pending });
    } catch (error) {
      status.textContent = String(error);
      busy(false);
    }
  };
  void refresh(false);
  setInterval(() => refresh(false), 6 * 60 * 60 * 1000);
}
void setupUpdates();
void setupSaves();
setupMetadata(() => view.refreshMetadata());
