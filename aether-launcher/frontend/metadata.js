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

function key(game) {
  return JSON.stringify([game.steam_app_id ?? null, game.title.trim().toLowerCase()]);
}

const requests = new Map();
const catalog = new Map();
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
        const data = await linux.invoke("game_metadata", {title:game.title, app:game.steam_app_id ?? null});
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
      const app = game.steam_app_id || data?.steam_app_id;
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

function progressKey(game) {
  return "aether-achievements:" + (game.launch?.id ?? key(game));
}

function savedAchievements(game) {
  try {
    const items = JSON.parse(localStorage.getItem(progressKey(game)) ?? "[]");
    return new Set(Array.isArray(items) ? items.filter(item => typeof item === "string") : []);
  } catch {
    return new Set();
  }
}

async function achievementCatalog(app) {
  if (!catalog.has(app)) {
    if (catalog.size >= 128) catalog.delete(catalog.keys().next().value);
    catalog.set(app, linux.invoke("achievement_catalog", {app}).catch(() => {
      catalog.delete(app);
      return [];
    }));
  }
  return catalog.get(app);
}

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
  const box = document.createElement("details");
  box.className = "achievement-list";
  const summary = document.createElement("summary");
  summary.textContent = "Achievement lokal";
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
  note.textContent = "Memuat estimasi IGDB…";
  note.hidden = !linux;
  const done = savedAchievements(game);
  let items = [];
  function update() {
    const seconds = timeFor(game);
    played.textContent = seconds === null ? "—" : duration(seconds);
    const achieved = milestones.map(([name, threshold], i) => {
      const complete = seconds >= threshold;
      labels[i].textContent = name + (complete ? " · Terbuka" : " · Terkunci");
      return Number(complete);
    }).reduce((sum, item) => sum + item, 0);
    const checked = items.filter(item => done.has(item)).length;
    achievement.textContent = `${achieved + checked} / ${milestones.length + items.length}`;
  }
  content.append(automatic, status, list);
  box.append(summary, content);
  card.querySelector(".game-heading").after(stats, note);
  card.append(box);
  update();

  if (linux) {
    const details = lookup(game);
    const requested = revision;
    void details.then(data => {
      if (!card.isConnected || requested !== revision) return;
      story.textContent = data.story_seconds ? duration(data.story_seconds) : "Belum tersedia";
      note.textContent = data.story_seconds
        ? "Cerita utama · IGDB" + (data.completion_seconds ? " · 100% sekitar " + duration(data.completion_seconds) : "")
        : data.completion_seconds ? "100% sekitar " + duration(data.completion_seconds) + " · IGDB"
        : data.igdb_configured ? "Estimasi IGDB belum tersedia untuk judul ini." : "Layanan estimasi IGDB belum terhubung.";
      const app = game.steam_app_id || data.steam_app_id;
      if (!app) return;
      async function loadCatalog() {
        if (items.length || !box.open) return;
        items = [...new Set(await achievementCatalog(app))];
        if (!card.isConnected || requested !== revision || !items.length) return;
        status.textContent = "Centang achievement game yang sudah Anda raih. Progres tersimpan di perangkat ini.";
        list.replaceChildren(...items.map(name => {
          const row = document.createElement("li");
          const label = document.createElement("label");
          const check = document.createElement("input");
          check.type = "checkbox";
          check.checked = done.has(name);
          check.onchange = () => {
            if (check.checked) done.add(name);
            else done.delete(name);
            try {
              localStorage.setItem(progressKey(game), JSON.stringify([...done]));
            } catch {
              if (check.checked) done.delete(name);
              else done.add(name);
              check.checked = !check.checked;
              status.textContent = "Progres gagal disimpan di perangkat ini.";
            }
            update();
          };
          label.append(check, document.createTextNode(" " + name));
          row.append(label);
          return row;
        }));
        update();
      }
      box.ontoggle = () => void loadCatalog();
      void loadCatalog();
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
