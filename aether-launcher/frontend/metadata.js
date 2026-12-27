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
  return game.steam_app_id || game.title.trim().toLowerCase();
}

export function artwork(game, host, kind, lazy = false) {
  host.querySelector(":scope > img")?.remove();
  const app = game.steam_app_id;
  const asset = kind === "cover" ? "library_600x900.jpg" : "library_hero.jpg";
  const steamUrl = Number.isInteger(app) && app > 0 ? `${steam}/${app}/${asset}` : null;
  const other = metadata.get(key(game))?.[kind];
  const sources = [steamUrl, other].filter(Boolean);
  if (!sources.length) return;
  const image = document.createElement("img");
  image.alt = "";
  image.decoding = "async";
  if (lazy) image.loading = "lazy";
  image.onerror = () => {
    if (sources.length) image.src = sources.shift();
    else image.remove();
  };
  image.src = sources.shift();
  host.prepend(image);
}

export function gameStats(game, card, onArtwork) {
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
  const update = () => {
    const seconds = timeFor(game);
    played.textContent = seconds === null ? "—" : duration(seconds);
  };
  card.querySelector(".game-heading").after(stats);
  update();

  const box = document.createElement("details");
  box.className = "achievement-list";
  const summary = document.createElement("summary");
  summary.textContent = "Achievement Steam";
  const content = document.createElement("div");
  content.className = "save-body";
  box.append(summary, content);
  card.append(box);

  function render(data) {
    if (!card.isConnected) return;
    if (data.cover || data.banner) onArtwork?.();
    const items = data.achievements ?? [];
    const unlocked = items.filter(item => item.unlocked).length;
    achievement.textContent = data.personal ? `${unlocked} / ${items.length}` :
      items.length ? `${items.length} tersedia` : "Belum tersedia";
    story.textContent = data.story_seconds ? duration(data.story_seconds) : "Belum tersedia";
    const note = document.createElement("p");
    note.textContent = data.story_seconds
      ? "Cerita utama · IGDB" + (data.completion_seconds ? " · 100% sekitar " + duration(data.completion_seconds) : "")
      : data.igdb_configured ? "Estimasi IGDB belum ditemukan untuk judul ini." : "Estimasi memakai IGDB jika terhubung.";
    box.before(note);
    const description = document.createElement("p");
    description.textContent = data.personal ? "Progres akun Steam" : items.length ? "Persentase pemain global Steam" :
      game.steam_app_id ? "Data Steam belum tersedia." : "Achievement Steam memerlukan App ID.";
    content.replaceChildren(description);
    if (items.length) {
      const list = document.createElement("ul");
      list.className = "locations";
      for (const item of items) {
        const row = document.createElement("li");
        const status = item.unlocked === true ? "Terbuka" : item.unlocked === false ? "Terkunci" :
          Number.isFinite(item.percent) ? new Intl.NumberFormat("id-ID", {maximumFractionDigits:1}).format(item.percent) + "%" : "—";
        row.textContent = item.name + " · " + status;
        list.append(row);
      }
      content.append(list);
    }
  }

  if (!linux) return update;
  const id = key(game);
  const cached = metadata.get(id);
  if (cached && Date.now() - cached.at < 900000) queueMicrotask(() => render(cached));
  else {
    const requested = revision;
    linux.invoke("game_metadata", {title:game.title, app:game.steam_app_id ?? null})
    .then(data => {
      if (requested !== revision) return;
      metadata.set(id, {...data, at:Date.now()});
      render(data);
    })
    .catch(() => { if (requested === revision && card.isConnected) render({}); });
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
        id.placeholder = reply.id || (form.dataset.provider === "steam" ? "17 angka" : "");
        const source = reply.source === "keyring" ? "Tersimpan di keyring." :
          reply.source === "environment" ? "Aktif dari pengaturan lingkungan lama." : "Belum dikonfigurasi.";
        status.textContent = (action === "test" || action === "save" ? "Tes koneksi berhasil. " : "") + source +
          (keyring ? "" : " Pasang libsecret (secret-tool) untuk menyimpan di keyring.");
        if (action === "save" || action === "clear") {
          form.reset();
          revision++;
          metadata.clear();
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
