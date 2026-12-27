const steam = "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps";
const metadata = new Map();
let revision = 0;
let playtimes = {};
let storageReady = false;
const listeners = new Set();
const linux = navigator.userAgent.includes("Linux") && window.__TAURI__?.core;

export function duration(seconds) {
  if (seconds < 60) return seconds ? "< 1 mnt" : "0 mnt";
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor(seconds / 60) % 60;
  return [hours && hours + " jam", minutes && minutes + " mnt"].filter(Boolean).join(" ");
}

export function timeFor(game) {
  return playtimes[game.launch?.id]?.seconds ?? (storageReady && game.launch ? 0 : null);
}

export async function loadPlaytimes() {
  if (!linux) return;
  try {
    playtimes = await linux.invoke("playtimes");
    storageReady = true;
    for (const update of listeners) update();
  } catch (error) {
    console.warn("Waktu bermain tidak tersedia.", error);
  }
}

export function onPlaytime(update) {
  listeners.add(update);
}

function installedSteamApp(game) {
  // A standalone install can declare an ID unrelated to its store listing.
  return game.installation ? null : game.steam_app_id ?? null;
}

function key(game) {
  return JSON.stringify([installedSteamApp(game), game.title.trim().toLowerCase()]);
}

const requests = new Map();
const queue = [];
let running = 0;

function runMetadata() {
  while (running < 3 && queue.length) {
    running++;
    queue.shift()().finally(() => { running--; runMetadata(); });
  }
}

function lookup(game) {
  const id = key(game);
  const cached = metadata.get(id);
  if (cached && Date.now() - cached.at < 900000) return Promise.resolve(cached);
  if (requests.has(id)) return requests.get(id);
  const requested = revision;
  const pending = new Promise(resolve => {
    queue.push(async () => {
      try {
        const data = await linux.invoke("game_metadata", {title:game.title, app:installedSteamApp(game)});
        if (requested === revision) {
          if (metadata.size >= 256) metadata.delete(metadata.keys().next().value);
          metadata.set(id, {...data, at:Date.now()});
        }
        resolve(requested === revision ? data : {});
      } catch {
        resolve({});
      } finally {
        if (requests.get(id) === pending) requests.delete(id);
      }
    });
  });
  requests.set(id, pending);
  runMetadata();
  return pending;
}

const artJobs = new WeakMap();
const visibleArt = new IntersectionObserver(entries => {
  for (const entry of entries) {
    if (!entry.isIntersecting) continue;
    visibleArt.unobserve(entry.target);
    artJobs.get(entry.target)?.();
  }
}, {rootMargin:"80px"});

export function artwork(game, host, kind, lazy = false) {
  visibleArt.unobserve(host);
  host.querySelector(":scope > img")?.remove();
  const render = async () => {
    const image = document.createElement("img");
    image.alt = "";
    image.decoding = "async";
    const primary = kind === "cover" ? "library_600x900.jpg" : "library_hero.jpg";
    const fallback = kind === "cover" ? "capsule_616x353.jpg" : "header.jpg";
    const tried = new Set();
    let fetched = false;
    let data = metadata.get(key(game));
    async function next() {
      const app = data?.steam_app_id ?? installedSteamApp(game);
      const sources = [data?.[kind], app && `${steam}/${app}/${primary}`,
        app && `${steam}/${app}/${fallback}`];
      const url = sources.find(source => source && !tried.has(source));
      if (!url && linux && !fetched) {
        fetched = true;
        data = await lookup(game);
        return next();
      }
      if (artJobs.get(host) !== render || !host.isConnected) return;
      if (!url) {
        image.remove();
        return;
      }
      tried.add(url);
      image.src = url;
      if (!image.isConnected) host.prepend(image);
    }
    image.onerror = () => void next();
    await next();
  };
  artJobs.set(host, render);
  if (lazy) visibleArt.observe(host);
  else void render();
}

const milestones = [
  ["Mulai bermain", 1],
  ["Bermain 1 jam", 3600],
  ["Bermain 10 jam", 36000],
];

export function gameStats(game, card) {
  const stats = document.createElement("dl");
  stats.className = "stats";
  function metric(label, value) {
    const group = document.createElement("div");
    const term = document.createElement("dt");
    term.textContent = label;
    const data = document.createElement("dd");
    data.textContent = value;
    group.append(term, data);
    stats.append(group);
    return data;
  }
  const played = metric("Waktu di Aether", "—");
  const achievement = metric("Achievement", "—");
  const story = metric("Estimasi tamat", "—");
  const overview = document.createElement("section");
  overview.className = "game-overview";
  const about = document.createElement("h2");
  about.textContent = "Tentang game";
  const description = document.createElement("p");
  description.textContent = linux ? "Memuat deskripsi…" : "Deskripsi belum tersedia.";
  overview.append(about, description);
  const estimate = document.createElement("section");
  estimate.className = "completion-panel";
  const estimateTitle = document.createElement("h2");
  estimateTitle.textContent = "Estimasi waktu tamat";
  const estimateHeading = document.createElement("div");
  estimateHeading.className = "completion-heading";
  const external = document.createElement("button");
  external.type = "button";
  external.textContent = "Buka HowLongToBeat";
  external.hidden = !linux;
  let completionTitle = game.title;
  let completionId = null;
  const externalStatus = document.createElement("p");
  externalStatus.setAttribute("role", "status");
  external.onclick = async () => {
    externalStatus.textContent = "";
    try {
      await linux.invoke("open_completion", {title: completionTitle, id: completionId});
    } catch (error) {
      externalStatus.textContent = String(error);
    }
  };
  estimateHeading.append(estimateTitle, external);
  const times = document.createElement("dl");
  times.className = "completion-times";
  times.hidden = true;
  const box = document.createElement("details");
  box.className = "achievement-list";
  box.open = true;
  const summary = document.createElement("summary");
  summary.textContent = "Achievement game";
  const content = document.createElement("div");
  content.className = "save-body";
  const status = document.createElement("p");
  status.setAttribute("role", "status");
  const automatic = document.createElement("ul");
  automatic.className = "locations";
  const labels = milestones.map(() => document.createElement("li"));
  automatic.append(...labels);
  const list = document.createElement("ul");
  list.className = "locations";
  const note = document.createElement("p");
  note.textContent = linux ? "Memuat estimasi…" : "Estimasi belum tersedia.";
  estimate.append(estimateHeading, times, note, externalStatus);
  status.textContent = linux ? "Memuat achievement…" : "Achievement lokal tersedia di Linux.";
  const showMore = document.createElement("button");
  showMore.type = "button";
  showMore.textContent = "Lihat semua achievement";
  showMore.hidden = true;
  let expanded = false;
  showMore.onclick = () => {
    expanded = !expanded;
    renderAchievements();
  };
  const diagnosis = document.createElement("details");
  const diagnosisTitle = document.createElement("summary");
  diagnosisTitle.textContent = "File yang perlu diperiksa";
  const diagnosisPaths = document.createElement("ul");
  diagnosis.append(diagnosisTitle, diagnosisPaths);
  diagnosis.hidden = true;
  let app;
  let pending = false;
  let requestedPlaytime;
  let items = [];
  let showSpoilers = false;
  const spoiler = document.createElement("button");
  spoiler.type = "button";
  spoiler.textContent = "Tampilkan spoiler achievement";
  spoiler.setAttribute("aria-pressed", "false");
  spoiler.hidden = true;
  spoiler.onclick = () => {
    showSpoilers = !showSpoilers;
    spoiler.setAttribute("aria-pressed", String(showSpoilers));
    renderAchievements();
  };

  function renderAchievements() {
    showMore.hidden = items.length <= 4;
    showMore.textContent = expanded ? "Tampilkan lebih sedikit" : `Lihat semua ${items.length} achievement`;
    const visible = expanded ? items : items.slice(0, 4);
    list.replaceChildren(...visible.map(item => {
      const row = document.createElement("li");
      row.className = "achievement-row";
      const hidden = item.hidden && !item.unlocked && !showSpoilers;
      const source = item.unlocked ? item.icon : item.locked_icon;
      if (source && !hidden) {
        const image = document.createElement("img");
        image.src = source;
        image.alt = "";
        image.loading = "lazy";
        row.append(image);
      }
      const details = document.createElement("div");
      const title = document.createElement("strong");
      const description = document.createElement("span");
      const state = document.createElement("small");
      title.textContent = hidden ? "Achievement tersembunyi" : item.name;
      description.textContent = hidden ? "" : item.description;
      state.textContent = item.unlocked === null ? "Progres belum diketahui"
        : item.unlocked ? "Terbuka" : "Terkunci";
      details.append(title, description, state);
      row.append(details);
      return row;
    }));
  }
  async function loadAchievements() {
    if (!box.open || !app || pending) return;
    pending = true;
    requestedPlaytime = timeFor(game);
    status.textContent = "Memuat achievement…";
    diagnosis.hidden = true;
    try {
      const {items: fetched, progress_available: available, progress_hint: hint, progress_candidates: candidates = []} = await linux.invoke("game_achievements", {
        app, id: game.launch?.id ?? "",
      });
      if (!card.isConnected) return;
      items = fetched;
      status.textContent = !items.length ? "Game ini belum memiliki daftar achievement di Steam."
        : available ? "Progres dari perangkat ini." : hint || "Progres lokal belum tersedia.";
      achievement.textContent = available && items.length
        ? `${items.filter(item => item.unlocked).length} / ${items.length}` : "—";
      diagnosisPaths.replaceChildren(...candidates.map(path => {
        const row = document.createElement("li");
        row.textContent = path;
        return row;
      }));
      diagnosis.hidden = candidates.length === 0;
      spoiler.hidden = !items.some(item => item.hidden && !item.unlocked);
      renderAchievements();
    } catch {
      if (card.isConnected) status.textContent = "Katalog achievement Steam belum tersedia.";
    } finally {
      pending = false;
      if (card.isConnected && requestedPlaytime !== timeFor(game)) void loadAchievements();
    }
  }
  function update() {
    const seconds = timeFor(game);
    played.textContent = seconds === null ? "—" : duration(seconds);
    milestones.forEach(([name, threshold], i) => {
      labels[i].textContent = name + (seconds >= threshold ? " · Terbuka" : " · Terkunci");
    });
    if (seconds !== requestedPlaytime) void loadAchievements();
  }
  const activity = document.createElement("details");
  const activityTitle = document.createElement("summary");
  activityTitle.textContent = "Milestone Aether";
  activity.append(activityTitle, automatic);
  content.append(status, diagnosis, spoiler, list, showMore, activity);
  box.append(summary, content);
  const anchor = card.querySelector(".play-state") || card.querySelector(".game-heading");
  anchor.after(stats, overview, estimate, box);
  update();

  if (linux) {
    const details = lookup(game);
    const requested = revision;
    void details.then(async data => {
      if (!card.isConnected || requested !== revision) return;
      description.textContent = data.description || "Deskripsi belum tersedia.";
      completionTitle = data.catalog_title || game.title;
      app = data.steam_app_id ?? installedSteamApp(game);
      if (app) {
        box.ontoggle = () => void loadAchievements();
        void loadAchievements();
      } else {
        status.textContent = "Judul ini belum cocok dengan katalog Steam.";
      }

      const hltb = await linux.invoke("game_completion", {
        title: completionTitle, app: app ?? null,
      }).catch(() => null);
      if (!card.isConnected || requested !== revision) return;
      const main = hltb ? hltb.main_seconds : data.story_seconds;
      const extras = hltb?.extras_seconds;
      const full = hltb ? hltb.completion_seconds : data.completion_seconds;
      if (hltb) completionId = hltb.id;
      story.textContent = main ? duration(main) : full ? duration(full) : "Belum tersedia";
      const rows = [];
      for (const [label, seconds] of [["Cerita utama", main], ["Cerita + sampingan", extras], ["100%", full]]) {
        if (!seconds) continue;
        const group = document.createElement("div");
        const term = document.createElement("dt");
        term.textContent = label;
        const value = document.createElement("dd");
        value.textContent = duration(seconds);
        group.append(term, value);
        rows.push(group);
      }
      times.replaceChildren(...rows);
      times.hidden = !rows.length;
      note.textContent = hltb ? "Sumber HowLongToBeat"
        : rows.length ? "Sumber IGDB" : "Estimasi belum tersedia di Aether.";
    });
  }
  return update;
}

export function setupMetadata(refresh) {
  if (!linux) return;
  const panel = document.getElementById("metadataSettings");
  panel.hidden = false;
  const forms = [...panel.querySelectorAll("form")];
  const actions = forms.map(form => {
    const id = form.elements.namedItem("id");
    const secret = form.elements.namedItem("secret");
    const status = form.querySelector('[role="status"]');
    const save = form.querySelector('[type="submit"]');
    const test = form.querySelector('[data-action="test"]');
    const clear = form.querySelector('[data-action="clear"]');
    let busy = false;
    let keyring = true;

    async function run(action) {
      if (busy) return;
      const entered = id.value.trim() || secret.value;
      if ((action === "save" || action === "test" && entered) && (!id.value.trim() || !secret.value)) {
        status.textContent = "Isi ID dan kunci. Untuk mengetes kredensial yang sudah tersimpan, kosongkan kedua kolom.";
        return;
      }
      busy = true;
      for (const control of form.elements) control.disabled = true;
      status.textContent = "Memeriksa…";
      try {
        const send = action === "save" || action === "test" && entered;
        const reply = await linux.invoke("metadata_setup", {
          provider: form.dataset.provider,
          action,
          id: send ? id.value : null,
          secret: send ? secret.value : null,
        });
        keyring = reply.keyring_available;
        clear.hidden = reply.source !== "keyring";
        id.placeholder = reply.id || "";
        const source = reply.source === "keyring" ? "Tersimpan di keyring." :
          reply.source === "managed" ? "Terhubung melalui layanan Aether." :
          reply.source === "environment" ? "Aktif dari pengaturan lingkungan lama." : "Belum dikonfigurasi.";
        status.textContent = (action === "test" || action === "save" ? "Tes koneksi berhasil. " : "") + source +
          (keyring ? "" : " Pasang libsecret (secret-tool) untuk menyimpan di keyring.");
        if (action === "save" || action === "clear") {
          form.reset();
          revision++;
          metadata.clear();
          requests.clear();
          refresh();
        }
      } catch (error) {
        status.textContent = String(error);
      } finally {
        secret.value = "";
        for (const control of form.elements) control.disabled = false;
        save.disabled = !keyring;
        busy = false;
      }
    }
    form.onsubmit = event => { event.preventDefault(); void run("save"); };
    test.onclick = () => run("test");
    clear.onclick = () => run("clear");
    return run;
  });
  panel.ontoggle = () => {
    if (panel.open) for (const run of actions) void run("status");
  };
}
